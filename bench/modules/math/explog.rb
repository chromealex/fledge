# Powers, logarithms and rounding over 5 million points.
s = 0.0
5_000_000.times do |i|
  x = i * 0.000002
  s += x**1.5 + Math.exp(-x) + Math.log(x + 1.0) + Math.log2(x + 1.0) + Math.log10(x + 1.0) + (x * 3.7).round + x.ceil + (-x).truncate
end
puts s.to_i
