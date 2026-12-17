# Formats a million times in UTC; prints the total length and the last text.
total = 0
last = ""
1_000_000.times do |i|
  last = Time.at((1_700_000_000_000 + i * 7_919_123) / 1000).utc.strftime("%Y-%m-%dT%H:%M:%S %a %b %j")
  total += last.size
end
puts total, last
