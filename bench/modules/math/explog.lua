-- Powers, logarithms and rounding over 5 million points.
local exp, log, floor, ceil = math.exp, math.log, math.floor, math.ceil
local L2, L10 = log(2), log(10)
local s = 0.0
for i = 0, 4999999 do
    local x = i * 0.000002
    local r = x * 3.7
    s = s + x ^ 1.5 + exp(-x) + log(x + 1.0) + log(x + 1.0) / L2 + log(x + 1.0) / L10 + floor(r + 0.5) + ceil(x) - floor(x)
end
print(math.floor(s))
