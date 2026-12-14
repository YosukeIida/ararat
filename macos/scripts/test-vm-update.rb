require "socket"
require "stringio"
require "tmpdir"

class TCPServer
  def self.new(host, port)
    raise unless [host, port] == ["127.0.0.1", 8765]
    self
  end

  def self.accept
    throw :served if @served
    @served = true
    @socket = StringIO.new("GET #{@path} HTTP/1.1\r\nHost: localhost\r\n\r\n")
  end

  def self.request(path, mode, feed)
    @served = false
    @path = path
    ARGV.replace([feed, mode])
    catch(:served) { load File.join(__dir__, "vm-update-server.rb") }
    @socket.string.split("\r\n\r\n", 2).last
  end
end

Dir.mktmpdir do |feed|
  xml = "<rss/><!-- sparkle-signatures:\nedSignature: ABCD\n-->"
  File.write(File.join(feed, "appcast.xml"), xml)
  File.write(File.join(feed, "Ararat-Preview-1001.zip"), "zip")
  raise unless TCPServer.request("/appcast.xml?q=1", "valid", feed).end_with?(xml)
  raise unless TCPServer.request("/appcast.xml", "invalid", feed).end_with?(xml.sub("ABCD", "BBCD"))
  raise unless TCPServer.request("/Ararat-Preview-1001.zip", "valid", feed).end_with?("zip")
  raise unless TCPServer.request("/appcast.xml", "stay", feed).end_with?(xml)
  raise unless TCPServer.request("/stay", "leave", feed).include?("<title>Stay</title>")
  raise unless TCPServer.request("/stay", "stay", feed).include?("<title>Stay</title>")
  raise unless TCPServer.request("/stay", "valid", feed).start_with?("HTTP/1.1 404")
  raise unless TCPServer.request("/other", "valid", feed).start_with?("HTTP/1.1 404")
end

require_relative "vm-update-stay"
blocked = "time pid=1077 blocked recovering active=false front=com.apple.UserNotificationCenter frontPID=1171 gate=active"
known = "UserNotificationCenter pid=1171 prompt=preview-local-network"
unknown = "UserNotificationCenter pid=1171 prompt=unknown"
raise unless blocked_alert([blocked], [known], "1077") == known
raise unless blocked_alert([blocked], [], "1077") == unknown
raise unless blocked_alert([blocked], [known.sub("1171", "1111")], "1077") == unknown
raise unless blocked_alert([blocked.sub("gate=active", "gate=frontmost")], [unknown], "1077") == unknown
raise if blocked_alert([blocked.sub("gate=active", "gate=warn")], [known], "1077")
raise if blocked_alert([blocked.sub("UserNotificationCenter", "finder")], [known], "1077")
raise if blocked_alert([blocked], [known], "1078")
raise if blocked_alert([blocked.sub("blocked ", "")], [known], "1077")

Dir.mktmpdir do |root|
  File.write(File.join(root, "browser.log"), blocked)
  [known, unknown].each do |alert|
    File.write(File.join(root, "alert-blocked.log"), alert)
    system(RbConfig.ruby, File.join(__dir__, "vm-update-stay.rb"), root, "blocked", "1077", out: File::NULL)
    raise unless $?.exitstatus == 3
  end
end

prefix = ["armed", "will-relaunch", "quit local sparkle", "stay", "survived", "cmd-q", "cmd-q chromium flash didSend"]
shown = prefix + ["quit local user", "dispatched", "panel", "cancelled", "alive"]
bypassed = prefix + ["quit local sparkle", "dispatched", "stay", "alive"]
accepted = "quit_termination_accepted quit_armed=0 browsers=1 activation_policy=0 app_controller_keep_alive=1"
cancelled = "quit_appkit_cancelled quit_armed=1 browsers=1 activation_policy=0 app_controller_keep_alive=1"
bypass = "quit_confirmation origin=sparkle outcome=bypassed"
request = ["sparkle_vm will-relaunch", "appkit_terminate origin=other", bypass, accepted, cancelled,
           "sparkle_vm cmd-q", "sparkle_vm cmd-q chromium flash didSend"]
panel = request + ["quit_confirmation origin=other outcome=deferred", "sparkle_vm dispatched",
                   "quit_confirmation origin=other outcome=cancelled", "sparkle_vm alive"]
second = request + [bypass, accepted, "sparkle_vm dispatched", cancelled, "sparkle_vm alive"]
def result(events, log, mode = "stay")
  tagged = log.map { |line| "Ararat[1050:1] [net.iodine2.ararat:lifecycle] #{line}" }
  stay_result(events, tagged, mode, "1050")
end

raise if result(bypassed, second) || result(shown, second) || result(bypassed, panel)
raise if result(shown, panel.map { |line| line.sub("origin=other outcome=cancelled", "origin=menuKeyboard outcome=cancelled") })
raise if result(shown, panel.map { |line| line.sub("origin=other outcome=", "origin=commandBar outcome=") })
left = shown.take(10) + ["accepted", "leave"]
exit_log = request + ["quit_confirmation origin=other outcome=deferred", "sparkle_vm dispatched",
                      "quit_confirmation origin=other outcome=accepted", accepted, "sparkle_vm leave"]
[[shown, panel, "stay"], [left, exit_log, "leave"]].each do |events, log, mode|
  raise if result(events, log, mode == "stay" ? "leave" : "stay")
  raise if result(events, log, "invalid")
  menu = events.map { |line| line.sub("cmd-q chromium flash didSend", "cmd-q menu terminate") }
  via_menu = log.map { |line| line.sub("cmd-q chromium flash didSend", "cmd-q menu terminate") }.insert(6, "appkit_terminate origin=menu")
  raise if result(menu, log, mode) || result(events, via_menu, mode)
  [[events, log], [menu, via_menu]].each do |steps, records|
    raise unless result(steps, records, mode) == "other"
    keyboard = records.map { |line| line.sub("origin=other outcome=", "origin=menuKeyboard outcome=") }
    raise unless result(steps, keyboard, mode) == "menuKeyboard"
    tagged = records.map { |line| "Ararat[1050:1] [net.iodine2.ararat:lifecycle] #{line}" }
    raise if stay_result(steps, tagged, mode, "1051")
    tagged[6].sub!("1050:", "1051:")
    raise if stay_result(steps, tagged, mode, "1050")
    raise if result(steps, records.dup.insert(6, log[1]), mode)
    raise if result(steps, records.dup.tap { |lines| lines[6] = log[1] }, mode)
    raise if result(steps, records.dup.tap { |lines| lines[1] = via_menu[6] }, mode)
    raise if result(steps.dup.tap { |lines| lines[2] = "quit apple sparkle" }, records, mode)
    (0..steps.size).each do |index|
      observed = result(steps.dup.insert(index, "cycle-finished Sparkle 7"), records, mode)
      raise unless !!observed == (index > steps.index("panel"))
    end
    raise if result(steps + ["cycle-finished ok", "cycle-finished ok"], records, mode)
    raise if result(steps + ["cycle-finished unknown"], records, mode)
    [steps, records].each_with_index do |sequence, side|
      sequence.each_index do |index|
        missing = sequence.dup
        missing.delete_at(index)
        duplicate = sequence.dup.insert(index, sequence[index])
        swapped = sequence.dup
        swapped[index], swapped[index - 1] = swapped[index - 1], swapped[index]
        [missing, duplicate, swapped].each do |bad|
          pair = [steps, records]
          pair[side] = bad
          raise if result(*pair, mode)
        end
      end
    end
  end
end
["chromium", "chromium flash", "chromium didSend flash", "chromium flash didSend flash",
 "menu flash didSend", "menu terminate didSend", "menu terminate terminate", "unknown"].each do |path|
  events = shown.dup
  events[6] = "cmd-q #{path}"
  log = panel.dup
  log[6] = "sparkle_vm #{events[6]}"
  log.insert(6, "appkit_terminate origin=menu") if path.start_with?("menu")
  raise if result(events, log)
end

Dir.mktmpdir do |root|
  app = File.join(root, "Ararat Preview.app")
  File.write(File.join(root, "exited-1000"), "1000 1050 #{app}\n")
  restart = File.join(root, "restart")
  started = File.join(root, "started-1001")
  observe = -> { restart_result(root, "1050", Time.now) }
  raise unless observe.call == "not observed within window"
  File.write(started, "1001 1051 #{app}\n")
  raise unless observe.call.start_with?("unknown")
  ["1001 1050 #{app}", "1001 1051 /other", "invalid"].each do |bad|
    File.write(restart, bad)
    raise unless observe.call.start_with?("unknown")
  end
  File.write(restart, "1001 1051 #{app}\n")
  File.write(started, File.read(restart))
  raise unless observe.call.match?(/build=1001 pid=1051 at=\d+.* startup=\d+/)
  raise unless restart_result(root, "1050", Time.at(0)).start_with?("unknown")
end
