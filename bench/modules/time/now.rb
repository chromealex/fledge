# Reads the wall clock and the monotonic clock 10 million times each.
recent = 0
ok = 0
last = 0
10_000_000.times do
  recent += 1 if Process.clock_gettime(Process::CLOCK_REALTIME, :millisecond) > 1_600_000_000_000
  m = Process.clock_gettime(Process::CLOCK_MONOTONIC, :nanosecond)
  ok += 1 if m >= last
  last = m
end
puts recent, ok
