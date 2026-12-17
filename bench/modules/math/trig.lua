-- Trigonometry over 5 million points.
local sin, cos, tan, asin, sqrt = math.sin, math.cos, math.tan, math.asin, math.sqrt
local atan2 = math.atan2 or math.atan
local s = 0.0
for i = 0, 4999999 do
    local x = i * 0.000002
    s = s + sin(x) * cos(x) + tan(x * 0.1) + atan2(x, 1.0 + x) + sqrt(x * x + 4.0) + asin(sin(x) * 0.5)
end
print(math.floor(s))
