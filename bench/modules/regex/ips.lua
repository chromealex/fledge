-- Lua patterns: no {1,3} and no \b; %d%d?%d? and frontiers %f[...] do the same here
local text = io.open(arg[1] .. "/log.txt"):read("*a")
local n = 0
for _ in text:gmatch("%f[%w_]%d%d?%d?%.%d%d?%d?%.%d%d?%d?%.%d%d?%d?%f[^%w_]") do
  n = n + 1
end
print(n)
