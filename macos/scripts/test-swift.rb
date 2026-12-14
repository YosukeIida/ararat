def record_status(log, command)
  code = $?.exitstatus || 128 + $?.termsig
  log.puts "\n#{command} exit status: #{code}"
  log.flush
  return if code.zero?

  warn "#{command} exited with #{code}. See #{log.path}"
  exit code
end

def test_groups(list)
  swift, xctest = list.lines(chomp: true).reject(&:empty?).partition { |id| id.end_with?(")") }
  raise "No Swift Testing tests listed" if swift.empty?
  raise "No XCTest tests listed" if xctest.empty?
  [swift, xctest]
end

def verify(swift, xctest, output)
  raise "Test failure" if output.match?(/^✘ Test run |^Note: Some test targets reported failures|^Test Suite .* failed at /)
  expected = xctest.group_by { |id| id.partition(".").first }.transform_values(&:size)
  started = output.scan(/^Test Suite '([^']+)\.xctest' started at /).flatten
  passed = output.scan(/^Test Suite '([^']+)\.xctest' passed at .*\n\s*Executed (\d+) tests?, with 0 failures/).
    map { |target, count| [target, count.to_i] }
  unless started.sort == expected.keys.sort && passed.sort == expected.sort
    raise "XCTest expected #{expected.inspect}, passed #{passed.inspect}"
  end

  results = expected.map { |target, count| "#{target}: #{count} XCTest passed" }
  targets = swift.group_by { |id| id.partition(".").first }.
    transform_values { |ids| ids.map { |id| id.split(/[.\/]/).last }.sort }
  runs = output.split(/^◇ Test run started\.$/, -1)
  raise "Unexpected Swift Testing summary" if runs.shift.to_s.match?(/^✔ Test run with /)
  runs.each do |run|
    started = run.scan(/^◇ Test (?!case passing )(.+\)) started\.$/).flatten
    skipped = run.scan(/^➜ Test (.+?\)) skipped(?:\.$|: .+$)/).flatten
    names = (started + skipped).sort
    target = targets.key(names)
    counts = run.scan(/^✔ Test run with (\d+) tests? in \d+ suites? passed after [\d.]+ seconds?\.$/).flatten
    unless target && counts == [names.size.to_s]
      raise "Swift Testing started #{started.size}, skipped #{skipped.size}, summaries #{counts.inspect}, expected #{targets.transform_values(&:size)}"
    end
    targets.delete(target)
    results << "#{target}: #{started.size} Swift Testing tests passed, #{skipped.size} skipped"
  end
  raise "Missing Swift Testing runs: #{targets.keys.join(', ')}" unless targets.empty?
  results
end

def self_test
  swift, xctest = test_groups("A.Sample/testExample\nA.active()\nB.motion()\nB.unavailable()\nB.other()\n")
  complete = <<~LOG
    Test Suite 'A.xctest' started at 10:00
    Test Suite 'A.xctest' passed at 10:00
      Executed 1 test, with 0 failures
    ◇ Test run started.
    ◇ Test active() started.
    ✔ Test run with 1 test in 0 suites passed after 0.001 seconds.
    ◇ Test run started.
    ➜ Test motion() skipped.
    ➜ Test unavailable() skipped: "reason"
    ◇ Test other() started.
    ✔ Test run with 3 tests in 0 suites passed after 0.001 seconds.
  LOG
  verify(swift, xctest, complete)
  verify(swift, xctest, complete.gsub(/^➜ Test (\S+) skipped.*$/, '◇ Test \1 started.'))
  [
    complete.sub("suites passed", "suites failed").sub("✔", "✘"),
    complete + "Note: Some test targets reported failures:\n",
    complete.sub(/^➜ Test motion.*$/, ""),
    complete.sub("motion()", "unavailable()"),
    complete.sub(/^◇ Test other.*$/, ""),
    complete.sub("3 tests", "1 test"),
    complete.sub(/^✔ Test run .*$/, ""),
    complete.sub(/◇ Test run started\..*?seconds\.\n/m, ""),
    complete.sub("Executed 1 test", "Executed 2 tests")
  ].each do |invalid|
    begin
      verify(swift, xctest, invalid)
    rescue RuntimeError
      next
    end
    abort "Accepted incomplete or failed run:\n#{invalid}"
  end
  puts "Swift test log checks passed"
end

if ARGV == ["--self-test"]
  self_test
  exit
end
abort "Usage: /usr/bin/ruby macos/scripts/test-swift.rb LOG | --self-test" unless ARGV.size == 1

File.open(ARGV.first, "w+") do |log|
  command = %w[swift test --package-path macos]
  list = IO.popen(command + ["list"], err: log, &:read)
  record_status(log, "swift test list")
  swift, xctest = test_groups(list)
  start = log.pos
  system(*command, "--skip-build", "--no-parallel", out: log, err: log)
  record_status(log, "swift test")
  log.seek(start)
  puts verify(swift, xctest, log.read)
rescue RuntimeError => error
  abort "#{error.message}. See #{log.path}"
end
