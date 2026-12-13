def stay_result(events)
  steps = events.dup
  index = steps.index { |event| event.start_with?("cycle-finished ") }
  if index
    cycle = steps.delete_at(index)
    return unless cycle.match?(/\Acycle-finished (ok|\S+ -?\d+)\z/)
  end
  prefix = %w[armed will-relaunch] + ["quit apple sparkle", "stay", "survived", "cmd-q"]
  case steps
  when prefix + ["quit local user", "dispatched", "panel", "cancelled", "alive"]
    result = "shown"
  when prefix + ["quit local sparkle", "dispatched", "stay", "alive"]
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
  result = stay_result(events) or abort "Incomplete or unexpected Stay sequence"
  puts "Observed Cmd+Q confirmation: #{result}"
end
