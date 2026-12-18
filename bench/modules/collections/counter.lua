local c, n, x = {}, 0, 1
for _ = 1, 5000000 do
  x = x * 48271 % 2147483647
  local k = x % 100000
  local v = c[k]
  if v then c[k] = v + 1 else c[k] = 1; n = n + 1 end
end
local counts = {}
for _, v in pairs(c) do counts[#counts + 1] = v end
table.sort(counts, function(a, b) return a > b end)
print(string.format("%d %d %d %d %d %d", n, counts[1], counts[2], counts[3], counts[4], counts[5]))
