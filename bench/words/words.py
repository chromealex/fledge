# Counts the words of a generated text and prints the most frequent ones.
from collections import Counter


def word(k):
    s = ""
    n = k
    while True:
        s += chr(ord("a") + n % 26)
        n //= 26
        if n == 0:
            return s


words = []
x = 42
for i in range(3000000):
    x = (x * 1103515245 + 12345) % 2147483648
    words.append(word((x // 64 % 300) * (x // 65536 % 300)))
text = " ".join(words)

counts = Counter(text.split(" "))
top = sorted(counts, key=lambda w: (-counts[w], w))
print(len(top))
for w in top[:10]:
    print(w, counts[w])
