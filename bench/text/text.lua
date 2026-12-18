-- Writes a million lines of CSV into one text, then splits, changes and joins them.
local function next(x) -- x * 1103515245 + 12345 modulo 2^31, exact in LuaJIT numbers too
  return ((x * 16838 % 32768) * 65536 + x * 20077 + 12345) % 2147483648
end

local lines = {}
local x = 42
for i = 0, 999999 do
  x = next(x)
  lines[i + 1] = string.format("%d,item%d,%d\n", i, x % 5000, math.floor(x / 5000) % 1000)
end
local csv = table.concat(lines)
print(#csv)

local total = 0
local out = {}
for line in csv:match("^%s*(.-)%s*$"):gmatch("[^\n]+") do
  local _, item, cell = line:match("^([^,]*),([^,]*),([^,]*)$")
  local price = tonumber(cell)
  if price >= 100 then
    total = total + price
    out[#out + 1] = item:upper() .. "=" .. cell
  end
end
local result = table.concat(out, ";")
print(total)
print(#result)
print(result:sub(1, 60))
