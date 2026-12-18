require 'set'
s = Set.new
x = 1
2_000_000.times do
  x = x * 48271 % 2147483647
  s << x % 1_000_000
end
hits = 0
2_000_000.times do
  x = x * 48271 % 2147483647
  hits += 1 if s.include?(x % 1_000_000)
end
500_000.times do
  x = x * 48271 % 2147483647
  s.delete(x % 1_000_000)
end
puts "#{s.size} #{hits}"
