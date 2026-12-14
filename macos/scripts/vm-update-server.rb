require "socket"

feed, mode = ARGV
xml = File.binread(File.join(feed, "appcast.xml"))
if mode == "invalid"
  abort "Missing feed signature" unless xml.sub!(/(edSignature:\s*)(\S)/) { $1 + ($2 == "A" ? "B" : "A") }
end
zip = File.join(feed, "Ararat-Preview-1001.zip")
server = TCPServer.new("127.0.0.1", 8765)
STDOUT.sync = true
puts "listening"
loop do
  socket = server.accept
  begin
    method, path = socket.gets.to_s.split
    while (line = socket.gets) && !line.strip.empty?
    end
    path = path.to_s.split("?").first
    if %w[stay leave].include?(mode) && method == "GET" && path == "/stay"
      page = "<!doctype html><title>Stay</title><p>Stay</p>"
      socket.write("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: #{page.bytesize}\r\nConnection: close\r\n\r\n#{page}")
      puts "sent /stay"
      next
    end
    unless method == "GET" && ["/appcast.xml", "/Ararat-Preview-1001.zip"].include?(path)
      socket.write("HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
      next
    end
    puts "GET #{path}"
    type, size = path == "/appcast.xml" ? ["application/xml", xml.bytesize] : ["application/zip", File.size(zip)]
    socket.write("HTTP/1.1 200 OK\r\nContent-Type: #{type}\r\nContent-Length: #{size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")
    path == "/appcast.xml" ? socket.write(xml) : IO.copy_stream(zip, socket)
    puts "sent #{path}"
  rescue Errno::EPIPE, Errno::ECONNRESET => error
    warn error.message
  ensure
    socket.close
  end
end
