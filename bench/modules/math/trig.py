# Trigonometry over 5 million points.
import math

s = 0.0
for i in range(5_000_000):
    x = i * 0.000002
    s += math.sin(x) * math.cos(x) + math.tan(x * 0.1) + math.atan2(x, 1.0 + x) + math.hypot(x, 2.0) + math.asin(math.sin(x) * 0.5)
print(int(s))
