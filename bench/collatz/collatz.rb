best = 0
best_n = 0
(1...5_000_000).each do |i|
  n = i
  steps = 0
  while n != 1
    n = n.even? ? n >> 1 : 3 * n + 1
    steps += 1
  end
  if steps > best
    best = steps
    best_n = i
  end
end
puts best_n
