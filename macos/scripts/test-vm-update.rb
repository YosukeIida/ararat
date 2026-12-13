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
  raise unless TCPServer.request("/other", "valid", feed).start_with?("HTTP/1.1 404")
end
