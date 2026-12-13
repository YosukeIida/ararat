require "time"

def blocked_alert(browser, snapshot, pid)
  blocked = browser.reverse.find { |line| line.include?(" pid=#{pid} blocked recovering ") }
  return unless blocked && blocked.match?(/ gate=(active|frontmost)\z/)
  owner = blocked[/ front=com\.apple\.UserNotificationCenter frontPID=([1-9]\d*) /, 1]
  return unless owner
  evidence = snapshot.find { |line| line == "UserNotificationCenter pid=#{owner} prompt=preview-local-network" }
  evidence || "UserNotificationCenter pid=#{owner} prompt=unknown"
end

def stay_result(events, lifecycle, mode, pid)
  pids = lifecycle.grep(/\[net\.iodine2\.ararat:lifecycle\]/).map { |line| line[/Ararat\[(\d+):/, 1] }.uniq
  return unless pid.to_s.match?(/\A[1-9]\d*\z/) && pids == [pid] && %w[stay leave].include?(mode)
  log = lifecycle.map { |line| line.split("[net.iodine2.ararat:lifecycle] ", 2).last }
                 .grep(/\A(?:sparkle_vm|appkit_terminate|quit_|shutdown_signal)/)
  request = ["sparkle_vm will-relaunch", "appkit_terminate origin=other",
             "quit_confirmation origin=sparkle outcome=bypassed"]
  accepted = /\Aquit_termination_accepted quit_armed=0 browsers=1 /
  cancelled = /\Aquit_appkit_cancelled quit_armed=1 browsers=1 /
  return unless log.shift(3) == request && accepted.match?(log.shift) && cancelled.match?(log.shift)
  return unless log.shift == "sparkle_vm cmd-q"
  steps = events.dup
  index = steps.index { |event| event.start_with?("cycle-finished ") }
  if index
    cycle = steps.delete_at(index)
    return unless steps.take(index).include?("panel") && cycle.match?(/\Acycle-finished (ok|\S+ -?\d+)\z/)
  end
  path = steps[6]
  return unless ["cmd-q menu terminate", "cmd-q chromium flash didSend"].include?(path)
  return if path == "cmd-q menu terminate" && log.shift != "appkit_terminate origin=menu"
  return unless log.shift == "sparkle_vm #{path}"
  prefix = ["armed", "will-relaunch", "quit local sparkle", "stay", "survived", "cmd-q", path]
  leave = mode == "leave"
  outcome = leave ? "accepted" : "cancelled"
  last = leave ? "leave" : "alive"
  return unless steps == prefix + ["quit local user", "dispatched", "panel", outcome, last]
  origin = log.shift.to_s[/\Aquit_confirmation origin=(menuKeyboard|other) outcome=deferred\z/, 1]
  return unless origin && log.shift == "sparkle_vm dispatched"
  return unless log.shift == "quit_confirmation origin=#{origin} outcome=#{outcome}"
  return if leave && !accepted.match?(log.shift)
  return unless log == ["sparkle_vm #{last}"]
  origin
end

def restart_result(root, pid, finish)
  marker = File.join(root, "restart")
  started = File.join(root, "started-1001")
  unless File.exist?(marker)
    return "unknown (missing restart evidence)" if File.exist?(started)
    return "not observed within window"
  end
  build, new_pid, path = File.read(marker).chomp.split(" ", 3)
  time = File.mtime(marker)
  return "unknown (invalid restart evidence)" unless %w[1000 1001].include?(build) &&
    new_pid.to_s.match?(/\A[1-9]\d*\z/) && new_pid != pid && path == File.join(root, "Ararat Preview.app") &&
    time.between?(File.mtime(File.join(root, "exited-1000")), finish)
  startup = if !File.exist?(started)
              "not observed"
            elsif build == "1001" && File.read(started) == File.read(marker) && File.mtime(started).between?(time, finish)
              File.mtime(started).utc.iso8601(6)
            else
              "inconsistent"
            end
  "build=#{build} pid=#{new_pid} at=#{time.utc.iso8601(6)} startup=#{startup}"
end

if $PROGRAM_NAME == __FILE__
  root, mode, pid = ARGV
  if mode == "blocked"
    browser = File.readlines(File.join(root, "browser.log"), chomp: true)
    snapshot = File.readlines(File.join(root, "alert-blocked.log"), chomp: true)
    alert = blocked_alert(browser, snapshot, pid) or exit 1
    puts "Inconclusive: foreground blocked by #{alert}. Save the guest VNC frame before stopping the VM."
    exit 3
  end
  events = File.readlines(File.join(root, "events"), chomp: true)
  puts events
  lifecycle = File.readlines(File.join(root, "lifecycle.log"), chomp: true)
  puts lifecycle.grep(/appkit_terminate|quit_|sparkle_vm/)
  origin = stay_result(events, lifecycle, mode, pid) or abort "Invalid Stay sequence, cycle or termination origin"
  puts "First request origin=other (sender unknown)"
  puts events.include?("cmd-q chromium flash didSend") ? "Cmd+Q route: Chromium (inferred from flash)" : "Cmd+Q route: menu"
  puts "Observed Cmd+Q confirmation: shown origin=#{origin} pid=#{pid}"
  cycle = events.index { |event| event.start_with?("cycle-finished ") }
  if cycle
    puts "#{events[cycle]} after #{events[cycle - 1]}"
  else
    puts "No cycle-finished observed from will-relaunch through #{events.last} for PID #{pid}"
  end
  if mode == "leave"
    puts "Manual exit pid=#{pid} at=#{File.mtime(File.join(root, 'exited-1000')).utc.iso8601(6)}"
    finish = Time.now.utc
    puts "Observation ended at=#{finish.iso8601(6)}"
    puts "Automatic restart: #{restart_result(root, pid, finish)}"
  end
end
