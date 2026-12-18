-- a table with true values is the set of Lua
local s, n, x = {}, 0, 1
for _ = 1, 2000000 do
  x = x * 48271 % 2147483647
  local k = x % 1000000
  if not s[k] then s[k] = true; n = n + 1 end
end
local hits = 0
for _ = 1, 2000000 do
  x = x * 48271 % 2147483647
  if s[x % 1000000] then hits = hits + 1 end
end
for _ = 1, 500000 do
  x = x * 48271 % 2147483647
  local k = x % 1000000
  if s[k] then s[k] = nil; n = n - 1 end
end
print(string.format("%d %d", n, hits))
