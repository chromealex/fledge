-- Shuffles 10 million numbers five times and picks from them; prints the sum, which shuffling keeps.
math.randomseed(1)
local random, n, items = math.random, 10000000, {}
for i = 1, n do items[i] = i - 1 end
for _ = 1, 5 do
    for i = n, 2, -1 do
        local j = random(1, i)
        items[i], items[j] = items[j], items[i]
    end
end
local picked, sum = 0, 0
for _ = 1, 1000000 do picked = picked + items[random(1, n)] end
for i = 1, n do sum = sum + items[i] end
print(string.format("%d", sum))
print(picked > 0)
