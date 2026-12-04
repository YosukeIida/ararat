#!/usr/bin/ruby
require "fileutils"
require "json"
require "socket"
require "tmpdir"

abort "usage: browser-performance.rb ARARAT_APP NEW_RESULTS_DIRECTORY" unless ARGV.size == 2
app, output = ARGV.map { |path| File.expand_path(path) }
abort "Ararat executable missing in #{app}" unless File.executable?(File.join(app, "Contents/MacOS/Ararat"))
Dir.mkdir(output)

server = TCPServer.new("127.0.0.1", 0)
port = server.addr[1]
origin = "http://127.0.0.1:#{port}"
Thread.new do
  loop do
    socket = server.accept
    Thread.new(socket) do |client|
      begin
        request = client.gets
        while (header = client.gets) && header != "\r\n"
        end
        id = request.to_s.split[1].to_s[%r{\A/(tab-\d+-\d+)\z}, 1]
        if id
          body = <<~HTML
            <!doctype html><title>Loading</title><style>body{background:#00ff00}</style>
            <p>#{id}</p>
            <script>requestAnimationFrame(() => requestAnimationFrame(() => document.title = "Ready #{id}"))</script>
          HTML
          client.write("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: #{body.bytesize}\r\nConnection: close\r\n\r\n#{body}")
        else
          client.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        end
      rescue IOError, SystemCallError
      ensure
        client.close
      end
    end
  end
end

scratch = Dir.mktmpdir("ararat-browser-perf-", "/tmp")
begin
  fixture = File.join(scratch, "fixture")
  Dir.mkdir(fixture)
  spaces = []
  items = []
  ([320] + [16] * 8).each_with_index do |size, index|
    space = index.zero? ? "perf-seed-space" : "space-#{index}"
    pin, today = ["pin", "today"].map { |section| "#{section}-#{space}" }
    spaces.concat([space, {
      id: space, title: "Perf #{index}", profile: { default: true },
      containerIDs: ["pinned", pin, "unpinned", today]
    }])
    ids = size.times.map { |tab| "tab-#{index}-#{tab}" }
    [[pin, []], [today, ids]].each do |id, children|
      items.concat([id, {
        id: id, childrenIds: children,
        data: { itemContainer: { containerType: { spaceItems: { _0: space } } } }
      }])
    end
    ids.each do |id|
      items.concat([id, {
        id: id, parentID: today, childrenIds: [],
        data: { tab: { savedURL: "#{origin}/#{id}", savedTitle: id } }
      }])
    end
  end
  abort "bad fixture dimensions" unless spaces.size / 2 == 9 && items.size / 2 - 18 == 448
  payload = { sidebar: { containers: [{ global: {} }, { spaces: spaces, items: items, topAppsContainerIDs: [] }] } }
  File.write(File.join(fixture, "StorableSidebar.json"), JSON.generate(payload))

  run = lambda do |name, directory, *flags|
    profile = File.join(directory, "profile")
    FileUtils.mkdir_p(profile)
    home = File.join(directory, "home")
    FileUtils.mkdir_p(home)
    stdout = File.join(output, "#{name}.jsonl")
    stderr = File.join(output, "#{name}.stderr")
    launched = Time.now.to_f.to_s
    ok = system("/usr/bin/open", "-nWa", app, "--stdout", stdout, "--stderr", stderr,
      "--env", "CFFIXED_USER_HOME=#{home}", "--env", "TMPDIR=#{scratch}/", "--env", "ARARAT_PERF_LAUNCH=#{launched}",
      "--args", "--ararat-browser-perf", "--ararat-sbperf-fixture=#{fixture}",
      "--user-data-dir=#{profile}", "--ararat-db=#{directory}/workspace.sqlite",
      "--use-mock-keychain", "--no-first-run", "--disable-background-networking",
      "--disable-component-update", "--no-proxy-server",
      "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1", *flags)
    result = File.readlines(stdout).reverse_each.lazy.map { |line| JSON.parse(line) rescue nil }
      .find { |entry| entry.is_a?(Hash) && entry["check"] == "browser-performance" }
    abort "#{name} failed: #{result && result['error']} (#{stdout}, #{stderr})" unless ok && result && result["ok"]
    result.fetch("measurements")
  end

  seed = File.join(scratch, "seed")
  FileUtils.mkdir_p(File.join(seed, "profile"))
  File.write(File.join(seed, "profile", "Local State"), JSON.generate(search: { suggest_enabled: false }))
  run.call("seed", seed, "--ararat-browser-perf-seed")
  history = File.join(seed, "profile", "Default", "History")
  abort "Chromium History missing from the synthetic profile" unless File.file?(history)
  now = (Time.now.to_i + 11_644_473_600) * 1_000_000
  IO.popen(["/usr/bin/sqlite3", "-bail", history], "w") do |db|
    db.write <<~SQL
      BEGIN;
      CREATE TEMP TABLE synthetic_ids AS
      WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n<20000)
      SELECT n, #{now} - n * 1000000 AS stamp FROM ids;
      INSERT INTO urls (url,title,visit_count,typed_count,last_visit_time,hidden)
        SELECT '#{origin}/synthetic-history/' || n, 'Synthetic history ' || n, 1, 0, stamp, 0 FROM synthetic_ids;
      INSERT INTO visits (url,visit_time,from_visit,transition,opener_visit)
        SELECT urls.id, stamp, 0, 0x30000001, 0 FROM synthetic_ids
        JOIN urls ON urls.url = '#{origin}/synthetic-history/' || n;
      COMMIT;
    SQL
  end
  abort "history seed failed" unless $?.success?

  runs = 3.times.map do |index|
    name = "run-#{index + 1}"
    path = File.join(scratch, name)
    FileUtils.cp_r(seed, path)
    flags = index == 1 ? ["--ararat-browser-perf-reverse"] : []
    run.call(name, path, *flags)
  end
  metrics = Hash.new { |hash, key| hash[key] = [] }
  median = lambda do |values|
    sorted = values.sort
    (sorted[(sorted.length - 1) / 2] + sorted[sorted.length / 2]) / 2.0
  end
  runs.each do |samples|
    samples.group_by { |sample| [sample.fetch("endpoint"), sample["pass"], sample["input"]].compact.join("/") }
      .each do |endpoint, observations|
        observations.first.keys.grep(/_(?:mib|ms)$|\Ams\z/).each do |unit|
          values = observations.map { |sample| sample.fetch(unit) }
          metrics[[endpoint, unit]] << (%w[hitch_ms queue_delay_ms].include?(unit) ? values.max : median.call(values))
        end
      end
  end
  File.open(File.join(output, "summary.md"), "w") do |table|
    table.puts "| Endpoint | Metric | Runs | Median (min–max) |", "|---|---|---:|---:|"
    metrics.each do |(endpoint, unit), values|
      table.printf("| %s | %s | %d | %.2f (%.2f–%.2f) |\n", endpoint, unit, values.size,
        median.call(values), values.min, values.max)
    end
    missing = runs.count { |samples| samples.any? { |sample| sample.key?("unavailable") } }
    table.puts "\nRestored surface unavailable in #{missing} of 3 runs. See the raw results for details." if missing.positive?
  end
ensure
  FileUtils.rm_rf(scratch)
end
