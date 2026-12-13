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
  raise unless TCPServer.request("/stay", "stay", feed).include?("<title>Stay</title>")
  raise unless TCPServer.request("/stay", "valid", feed).start_with?("HTTP/1.1 404")
  raise unless TCPServer.request("/other", "valid", feed).start_with?("HTTP/1.1 404")
end

require_relative "vm-update-stay"
prefix = ["armed", "will-relaunch", "quit apple sparkle", "stay", "survived", "cmd-q"]
shown = prefix + ["quit local user", "dispatched", "panel", "cancelled", "alive"]
bypassed = prefix + ["quit local sparkle", "dispatched", "stay", "alive"]
accepted = "quit_termination_accepted quit_armed=0 browsers=1 activation_policy=0 app_controller_keep_alive=1"
cancelled = "quit_appkit_cancelled quit_armed=1 browsers=1 activation_policy=0 app_controller_keep_alive=1"
bypass = "quit_confirmation origin=sparkle outcome=bypassed"
request = ["sparkle_vm will-relaunch", "appkit_terminate origin=quitAppleEvent", bypass, accepted, cancelled,
           "sparkle_vm cmd-q"]
panel = request + ["quit_confirmation origin=other outcome=deferred", "sparkle_vm dispatched",
                   "quit_confirmation origin=other outcome=cancelled", "sparkle_vm alive"]
second = request + [bypass, accepted, "sparkle_vm dispatched", cancelled, "sparkle_vm alive"]
raise unless stay_result(shown, panel) == "shown"
raise unless stay_result(shown.dup.insert(4, "cycle-finished ok"), panel) ==
  "shown-after-cycle-end (cycle-finished ok before survived)"
raise unless stay_result(shown.dup.insert(5, "cycle-finished Sparkle 7"), panel) ==
  "shown-after-cycle-end (cycle-finished Sparkle 7 before cmd-q)"
raise unless stay_result(shown.dup.insert(6, "cycle-finished ok"), panel).start_with?("shown-after-cycle-end ")
raise unless stay_result(bypassed.dup.insert(7, "cycle-finished ok"), second).start_with?("bypassed (")
raise if stay_result(shown.dup.insert(4, "cycle-finished ok", "cycle-finished ok"), panel)
raise if stay_result(shown.dup.insert(4, "cycle-finished unknown"), panel)
raise unless stay_result(bypassed, second) == "bypassed"
raise if stay_result(shown, second) || stay_result(bypassed, panel)
[[shown, panel], [bypassed, second]].each do |events, log|
  local = events.dup
  local[2] = "quit local sparkle"
  raise unless stay_result(local, log.map { |line| "Ararat[1053:1] [net.iodine2.ararat:lifecycle] #{line}" })
  %w[other menu].each do |origin|
    ambiguous = log.dup
    ambiguous[1] = "appkit_terminate origin=#{origin}"
    raise if stay_result(local, ambiguous) || stay_result(events, ambiguous)
  end
  raise if stay_result(local, log.dup.insert(6, log[1]))
  [events, log].each_with_index do |sequence, side|
    sequence.each_index do |index|
      missing = sequence.dup
      missing.delete_at(index)
      duplicate = sequence.dup.insert(index, sequence[index])
      [missing, duplicate, sequence.rotate].each do |bad|
        pair = [events, log]
        pair[side] = bad
        raise if stay_result(*pair)
      end
    end
  end
end
