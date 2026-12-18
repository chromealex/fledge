-- 50 million dice of 1 to 100 from a seeded generator; prints ten times their mean.
math.randomseed(42)
local random, n, sum = math.random, 50000000, 0
for _ = 1, n do
    sum = sum + random(1, 100)
end
print(math.floor((sum * 10 + n / 2) / n))
