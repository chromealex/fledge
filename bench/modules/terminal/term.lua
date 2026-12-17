-- terminal workloads in Lua with string.format and gsub; see term.fdg.
local work, n = arg[1], tonumber(arg[2])
local total = 0
for i = 0, n - 1 do
  if work == "style" then
    local s = string.format("\27[32m\27[1mitem %d\27[0m\27[0m \27[44m%d\27[0m", i, i)
    total = total + #(s:gsub("\27%[[%d;]*m", ""))
  else
    local part = n > 0 and math.min(i / n, 1) or 0
    local full = math.floor(part * 40)
    total = total + #string.format("[%s%s] %3d%%", string.rep("=", full), string.rep(" ", 40 - full), math.floor(part * 100))
  end
end
print(string.format("%d", total))
