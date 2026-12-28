require "base64"
require "find"
require "json"
require "openssl"
require "socket"
require "timeout"

class MediaFixture
  INIT = Base64.decode64(<<~MP4)
    AAAAHGZ0eXBpc281AAACAGlzbzVpc282bXA0MQAAAn9tb292AAAAbG12aGQAAAAAAAAAAA
    AAAAAAAKxEAAAAAAABAAABAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEAAAAAAAAA
    AAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAAAB43RyYWsAAABcdG
    toZAAAAAMAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAQEAAAAAAQAAAAAAAAAA
    AAAAAAAAAAEAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAACRlZHRzAAAAHGVsc3QAAA
    AAAAAAAQAAAAAAAAAAAAEAAAAAAVttZGlhAAAAIG1kaGQAAAAAAAAAAAAAAAAAAKxEAAAA
    AFXEAAAAAAAtaGRscgAAAAAAAAAAc291bgAAAAAAAAAAAAAAAFNvdW5kSGFuZGxlcgAAAA
    EGbWluZgAAABBzbWhkAAAAAAAAAAAAAAAkZGluZgAAABxkcmVmAAAAAAAAAAEAAAAMdXJs
    IAAAAAEAAADKc3RibAAAAH5zdHNkAAAAAAAAAAEAAABubXA0YQAAAAAAAAABAAAAAAAAAA
    AAAgAQAAAAAKxEAAAAAAA2ZXNkcwAAAAADgICAJQABAASAgIAXQBUAAAAAAPoAAAD6AAWA
    gIAFEhBW5QAGgICAAQIAAAAUYnRydAAAAAAAAPoAAAD6AAAAABBzdHRzAAAAAAAAAAAAAA
    AQc3RzYwAAAAAAAAAAAAAAFHN0c3oAAAAAAAAAAAAAAAAAAAAQc3RjbwAAAAAAAAAAAAAA
    KG12ZXgAAAAgdHJleAAAAAAAAAABAAAAAQAAAAAAAAAAAAAAAA==
  MP4

  def box(type, body)
    [8 + body.bytesize].pack("N") + type + body
  end

  def segment(index, marker)
    frames = "\x21\x10\0\0\0\x1c".b * 172
    moof = lambda do |offset|
      header = box("tfhd", [0x020038, 1, 1024, 6, 0x02000000].pack("N*"))
      time = box("tfdt", [0x01000000, 0, index * 172 * 1024].pack("N*"))
      run = box("trun", [1, 172, offset].pack("N*"))
      box("moof", box("mfhd", [0, index + 1].pack("N*")) + box("traf", header + time + run))
    end
    moof.call(moof.call(0).bytesize + 8) + box("mdat", frames) + box("free", marker)
  end

  def initialize
    first, second = Array.new(2) { OpenSSL::Random.random_bytes(32) }
    cipher = OpenSSL::Cipher.new("aes-128-cbc").encrypt
    key = cipher.random_key
    cipher.iv = "\0" * 16
    encrypted = cipher.update(segment(0, first)) + cipher.final
    @parts = [INIT, key, encrypted, segment(1, second), segment(0, second)]
    @markers = { ciphertext: encrypted.byteslice(256, 32), decrypted: first, clear: second }
  end

  def serve(path)
    UNIXServer.open(path) do |server|
      until IO.select([server], nil, nil, 0.25)
        raise "Playback stopped" if File.exist?(File.join(File.dirname(path), "closed"))
      end
      client = server.accept
      @parts.each { |part| client.write([part.bytesize].pack("N") + part) }
      client.close
    end
  end

  def scan(directory)
    hits = []
    files = 0
    Find.find(directory, ignore_error: false) do |path|
      next unless File.lstat(path).file?
      files += 1
      File.open(path, "rb") do |file|
        tail = "".b
        while (chunk = file.read(65536))
          bytes = tail + chunk
          @markers.each { |name, marker| hits << name if bytes.include?(marker) }
          tail = bytes.byteslice(-31, 31) || bytes
        end
      end
    end
    raise "No WebKit files inspected" if files.zero?
    hits.uniq
  end
end

if $PROGRAM_NAME == __FILE__
  abort unless ARGV.size == 1 && `/usr/sbin/sysctl -n kern.hv_vmm_present`.strip == "1" &&
               `/usr/bin/id -un`.strip == "lume"
  root = ARGV.first
  begin
    fixture = MediaFixture.new
    Timeout.timeout(90) do
      fixture.serve(File.join(root, "hls"))
      sleep 0.1 until File.exist?(File.join(root, "closed"))
    end
    sleep 2
    directory = File.expand_path("~/Library/WebKit")
    stores = JSON.parse(File.read(File.join(root, "Local State"))).fetch("ararat").fetch("protected_media")
    uuid, record = stores.find { |_, row| row["profile"] == "Profile 1" }
    abort "media-store persistent directory missing" unless
      File.directory?(File.join(directory, record.fetch("owner"), "WebsiteDataStore", uuid))
    hits = fixture.scan(directory)
    abort "media-store segment bytes found: #{hits.join(', ')}" unless hits.empty?
    puts "media-store no segment markers found"
  rescue StandardError
    abort "media-store segment check incomplete"
  end
end
