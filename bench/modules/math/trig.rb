# Trigonometry over 5 million points.
s = 0.0
5_000_000.times do |i|
  x = i * 0.000002
  s += Math.sin(x) * Math.cos(x) + Math.tan(x * 0.1) + Math.atan2(x, 1.0 + x) + Math.hypot(x, 2.0) + Math.asin(Math.sin(x) * 0.5)
end
puts s.to_i
