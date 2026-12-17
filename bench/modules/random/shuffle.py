# Shuffles 10 million numbers five times and picks from them; prints the sum, which shuffling keeps.
import random

random.seed(1)
items = list(range(10_000_000))
for _ in range(5):
    random.shuffle(items)
picked = 0
for _ in range(1_000_000):
    picked += random.choice(items)
print(sum(items))
print("true" if picked > 0 else "false")
