from collections import OrderedDict
cap = 50_000
l = OrderedDict()
x = 1
hits = 0
for i in range(3_000_000):
    x = x * 48271 % 2147483647
    k = x % 100_000
    if k in l:
        l.move_to_end(k)
        hits += 1
    else:
        if len(l) >= cap:
            l.popitem(last=False)
        l[k] = i
print(len(l), hits)
