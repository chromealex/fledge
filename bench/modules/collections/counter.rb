c = Hash.new(0)
x = 1
5_000_000.times do
  x = x * 48271 % 2147483647
  c[x % 100_000] += 1
end
puts ([c.size] + c.values.max(5)).join(" ")
