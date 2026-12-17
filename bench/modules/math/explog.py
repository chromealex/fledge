# Powers, logarithms and rounding over 5 million points.
import math

def round_half_away(x):
    return math.floor(x + 0.5) if x >= 0 else math.ceil(x - 0.5)

s = 0.0
for i in range(5_000_000):
    x = i * 0.000002
    s += math.pow(x, 1.5) + math.exp(-x) + math.log(x + 1.0) + math.log2(x + 1.0) + math.log10(x + 1.0) + round_half_away(x * 3.7) + math.ceil(x) + math.trunc(-x)
print(int(s))
