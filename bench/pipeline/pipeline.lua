-- Filters, changes and adds up five million numbers, 20 times with another limit.
local xs = {}
for i = 0, 4999999 do
  xs[i + 1] = i * 7919 % 1000003
end
local total = 0
for r = 1, 20 do
  local low = r * 40000
  for _, x in ipairs(xs) do
    if x > low then
      total = total + x * r % 1000
    end
  end
end
print(total)
