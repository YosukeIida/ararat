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
raise unless stay_result(shown) == "shown"
raise unless stay_result(shown.dup.insert(4, "cycle-finished ok")) ==
  "shown-after-cycle-end (cycle-finished ok before survived)"
raise unless stay_result(shown.dup.insert(5, "cycle-finished Sparkle 7")) ==
  "shown-after-cycle-end (cycle-finished Sparkle 7 before cmd-q)"
raise unless stay_result(shown.dup.insert(6, "cycle-finished ok")).start_with?("shown-after-cycle-end ")
raise unless stay_result(bypassed.dup.insert(7, "cycle-finished ok")).start_with?("bypassed (")
raise if stay_result(shown.dup.insert(4, "cycle-finished ok", "cycle-finished ok"))
raise if stay_result(shown.dup.insert(4, "cycle-finished unknown"))
raise unless stay_result(bypassed) == "bypassed"
[shown, bypassed].each do |events|
  events.each_index do |index|
    missing = events.dup
    missing.delete_at(index)
    raise if stay_result(missing)
  end
  raise if stay_result(events.dup.insert(5, "quit apple sparkle"))
  raise if stay_result(events.rotate)
end
