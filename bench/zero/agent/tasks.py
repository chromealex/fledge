"""Ten small tasks for the agent accuracy test (Fledge against Zero 0.3.4). Each fits Zero's compiled subset:
integers, fixed arrays, text literals, no floats or heap. `expected()` computes the exact output in Python."""


def fizz():
    return "".join(("FizzBuzz" if i % 15 == 0 else "Fizz" if i % 3 == 0 else "Buzz" if i % 5 == 0 else str(i)) + "\n" for i in range(1, 21))


def primes():
    n = 10000
    c = [False] * (n + 1)
    s = 0
    for i in range(2, n):
        if not c[i]:
            s += i
            for j in range(i * i, n + 1, i):
                c[j] = True
    return f"{s}\n"


def gcd_lcm():
    import math
    return f"{math.gcd(1071, 462)}\n{21 * 6 // math.gcd(21, 6)}\n{math.gcd(270, 192)}\n"


def collatz():
    best, bn = 0, 0
    for i in range(1, 10000):
        n, s = i, 0
        while n != 1:
            n = n // 2 if n % 2 == 0 else 3 * n + 1
            s += 1
        if s > best:
            best, bn = s, i
    return f"{bn} {best}\n"


def reverse_words():
    return " ".join(reversed("the quick brown fox jumps over the lazy dog".split())) + "\n"


def parse_ints():
    vals = []
    for f in "12,7,x,30,-4,5,,99z,8".split(","):
        try:
            if f.strip() != f or not f:
                raise ValueError
            vals.append(int(f))
        except ValueError:
            pass
    return f"{len(vals)} {sum(vals)} {max(vals)}\n"


def sort_nums():
    return " ".join(map(str, sorted([9, 4, 7, 1, 8, 2, 6, 3, 5, 0, 11, 10]))) + "\n"


def vowels():
    t = "Programming languages for agents should be small and regular"
    return f"vowels {sum(c in 'aeiouAEIOU' for c in t)} words {len(t.split())}\n"


def bsearch():
    sq = [i * i for i in range(1000)]
    out = []
    for q in (144, 145, 998001, 0, 1000000):
        out.append(str(sq.index(q)) if q in sq else "-1")
    return "\n".join(out) + "\n"


def rle():
    t = "aaabccddddde"
    out, i = "", 0
    while i < len(t):
        j = i
        while j < len(t) and t[j] == t[i]:
            j += 1
        out += t[i] + str(j - i)
        i = j
    return out + "\n"


TASKS = [
    ("t01-fizzbuzz", "Print the numbers 1 to 20, one per line, but print Fizz for multiples of 3, Buzz for multiples of 5 and FizzBuzz for multiples of both.", fizz),
    ("t02-primes", "Print the sum of all prime numbers below 10000, using a sieve of Eratosthenes over an array of 10001 flags.", primes),
    ("t03-gcd", "Write a function gcd(a, b) (Euclid's algorithm) and print, each on its own line: gcd(1071, 462), the least common multiple of 21 and 6 (computed with gcd), and gcd(270, 192).", gcd_lcm),
    ("t04-collatz", "For every start number from 1 to 9999, count the steps of the Collatz sequence until it reaches 1 (n/2 if n is even, else 3n+1). Print the start number with the most steps and that number of steps, separated by one space (the first such number if several tie).", collatz),
    ("t05-reverse", 'Take the text "the quick brown fox jumps over the lazy dog" (a literal in the program) and print its words in reverse order, separated by single spaces.', reverse_words),
    ("t06-parse", 'The text "12,7,x,30,-4,5,,99z,8" (a literal in the program) holds comma-separated fields. Fields that are valid decimal integers (an optional minus sign and digits only) count; skip every other field. Print the number of valid fields, their sum and their maximum, separated by single spaces. Use a function that returns an error (or the language\'s way of failing) for a field that is not a number.', parse_ints),
    ("t07-sort", "Sort the twelve numbers 9 4 7 1 8 2 6 3 5 0 11 10 (written in the program as an array) ascending with insertion sort that you write yourself, and print them on one line separated by single spaces.", sort_nums),
    ("t08-vowels", 'For the text "Programming languages for agents should be small and regular" (a literal in the program) print "vowels V words W", where V is the number of the letters a, e, i, o, u (either case) and W the number of words separated by spaces.', vowels),
    ("t09-bsearch", "Fill an array with the squares of 0 to 999 (0, 1, 4, ...). With a binary search function that you write, print for each of the queries 144, 145, 998001, 0, 1000000 the index of the query in the array, or -1 if it is not there, one per line.", bsearch),
    ("t10-rle", 'Run-length encode the text "aaabccddddde" (a literal in the program): print each run as its letter followed by its length, all on one line ("a3b1..."), then a line break.', rle),
]

if __name__ == "__main__":
    for name, text, f in TASKS:
        print(name, repr(f()))
