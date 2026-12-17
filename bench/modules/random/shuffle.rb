# Shuffles 10 million numbers five times and picks from them; prints the sum, which shuffling keeps.
r = Random.new(1)
items = (0...10_000_000).to_a
5.times { items.shuffle!(random: r) }
picked = 0
1_000_000.times { picked += items.sample(random: r) }
puts items.sum
puts picked > 0
