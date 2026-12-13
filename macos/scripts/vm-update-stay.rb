def stay_result(events, lifecycle)
  log = lifecycle.map { |line| line.split("[net.iodine2.ararat:lifecycle] ", 2).last }
                 .grep(/\A(?:sparkle_vm|appkit_terminate|quit_|shutdown_signal)/)
  request = ["sparkle_vm will-relaunch", "appkit_terminate origin=quitAppleEvent",
             "quit_confirmation origin=sparkle outcome=bypassed"]
  accepted = /\Aquit_termination_accepted quit_armed=0 browsers=1 /
  cancelled = /\Aquit_appkit_cancelled quit_armed=1 browsers=1 /
  return unless log.shift(3) == request && accepted.match?(log.shift) && cancelled.match?(log.shift)
  return unless log.shift == "sparkle_vm cmd-q"
  log.shift if ["appkit_terminate origin=other", "appkit_terminate origin=menu"].include?(log.first)
  steps = events.dup
  index = steps.index { |event| event.start_with?("cycle-finished ") }
  if index
    cycle = steps.delete_at(index)
    return unless cycle.match?(/\Acycle-finished (ok|\S+ -?\d+)\z/)
  end
  return unless ["quit apple sparkle", "quit local sparkle"].include?(steps[2])
  prefix = %w[armed will-relaunch] + [steps[2], "stay", "survived", "cmd-q"]
  case steps
  when prefix + ["quit local user", "dispatched", "panel", "cancelled", "alive"]
    return unless %w[menuKeyboard other].any? do |origin|
      log == ["quit_confirmation origin=#{origin} outcome=deferred", "sparkle_vm dispatched",
              "quit_confirmation origin=#{origin} outcome=cancelled", "sparkle_vm alive"]
    end
    result = "shown"
  when prefix + ["quit local sparkle", "dispatched", "stay", "alive"]
    return unless log.shift == "quit_confirmation origin=sparkle outcome=bypassed" &&
                  accepted.match?(log.shift) && log.shift == "sparkle_vm dispatched" &&
                  cancelled.match?(log.shift) && log == ["sparkle_vm alive"]
    result = "bypassed"
  else
    return
  end
  return result unless index
  return if index <= steps.index("will-relaunch")
  result += "-after-cycle-end" if index <= prefix.length
  "#{result} (#{cycle} before #{steps[index] || 'end of log'})"
end

if $PROGRAM_NAME == __FILE__
  events = File.readlines(ARGV.fetch(0), chomp: true)
  puts events
  lifecycle = File.readlines(ARGV.fetch(1), chomp: true)
  puts lifecycle.grep(/appkit_terminate|quit_|sparkle_vm/)
  result = stay_result(events, lifecycle) or abort "Inconclusive Stay sequence or termination origin"
  puts "Observed Cmd+Q confirmation: #{result}"
end
