# Filters, changes and adds up five million numbers, 20 times with another limit.
xs = (0...5_000_000).map { |i| i * 7919 % 1000003 }
total = 0
(1..20).each do |r|
  low = r * 40000
  total += xs.select { |x| x > low }.sum { |x| x * r % 1000 }
end
puts total
