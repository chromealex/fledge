# 50 million floats from 0 to 1; prints a hundred times their mean.
r = Random.new(7)
n = 50_000_000
sum = 0.0
n.times { sum += r.rand }
puts (sum / n * 100.0 + 0.5).to_i
