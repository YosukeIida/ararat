require 'ipaddr'
require 'socket'
require 'timeout'

address, lifetime = ARGV
ip = IPAddr.new(address, Socket::AF_INET)
abort 'Expected a specific IPv4 listen address' if ip.to_i.zero? || ip.to_s != address
lifetime = Integer(lifetime)
abort 'Expected a positive listener lifetime' unless lifetime.positive?

begin
  Timeout.timeout(lifetime) do
    TCPServer.open(address, 0) do |server|
      $stdout.sync = true
      puts server.local_address.ip_port
      loop { server.accept.close }
    end
  end
rescue Timeout::Error
  exit 0
end
