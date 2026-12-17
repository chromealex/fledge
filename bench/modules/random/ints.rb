# 50 million dice of 1 to 100 from a seeded generator; prints ten times their mean.
r = Random.new(42)
n = 50_000_000
sum = 0
n.times { sum += r.rand(1..100) }
puts (sum * 10 + n / 2) / n
