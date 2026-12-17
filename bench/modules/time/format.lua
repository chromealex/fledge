-- Formats a million times in UTC; prints the total length and the last text.
local date, total, last = os.date, 0, ""
for i = 0, 999999 do
    last = date("!%Y-%m-%dT%H:%M:%S %a %b %j", math.floor((1700000000000 + i * 7919123) / 1000))
    total = total + #last
end
print(total)
print(last)
