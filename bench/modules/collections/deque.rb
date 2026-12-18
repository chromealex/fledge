# Array: push/pop at the end, unshift/shift at the front are amortised O(1) in CRuby
d = []
sum = 0
10_000_000.times do |i|
  d.push(i)
  d.unshift(i) if i % 3 == 0
  sum += (d.shift || 0) if i % 2 == 0
  sum += (d.pop || 0) if i % 5 == 0
end
puts "#{d.size} #{sum}"
