local text = io.open(arg[1] .. "/log.txt"):read("*a")
local count, total = 0, 0
for took in text:gmatch("status=5%d%d took=(%d+)ms") do
  count = count + 1
  total = total + tonumber(took)
end
print(count .. " " .. total)
