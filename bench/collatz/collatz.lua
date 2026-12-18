-- no bit operators and no // in LuaJIT: halve with / (exact for even numbers)
local best, best_n = 0, 0
for i = 1, 4999999 do
  local n = i
  local steps = 0
  while n ~= 1 do
    if n % 2 == 0 then
      n = n / 2
    else
      n = 3 * n + 1
    end
    steps = steps + 1
  end
  if steps > best then
    best = steps
    best_n = i
  end
end
print(best_n)
