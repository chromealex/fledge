n = 800
a = Array.new(n * n) { |i| (i % 7).to_f }
b = Array.new(n * n) { |i| (i % 5).to_f }
c = Array.new(n * n, 0.0)
n.times do |i|
  n.times do |k|
    x = a[i * n + k]
    n.times { |j| c[i * n + j] += x * b[k * n + j] }
  end
end
puts c.sum.to_i
