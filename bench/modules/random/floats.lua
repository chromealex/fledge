-- 50 million floats from 0 to 1; prints a hundred times their mean.
math.randomseed(7)
local random, n, sum = math.random, 50000000, 0.0
for _ = 1, n do
    sum = sum + random()
end
print(math.floor(sum / n * 100.0 + 0.5))
