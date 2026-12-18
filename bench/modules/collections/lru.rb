# A Hash keeps insertion order: delete and store again to make a key recent, shift drops the oldest
cap = 50_000
l = {}
x = 1
hits = 0
3_000_000.times do |i|
  x = x * 48271 % 2147483647
  k = x % 100_000
  if (v = l.delete(k))
    l[k] = v
    hits += 1
  else
    l.shift if l.size >= cap
    l[k] = i
  end
end
puts "#{l.size} #{hits}"
