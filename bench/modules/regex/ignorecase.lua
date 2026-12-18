-- Lua patterns have neither (?i) nor |: lower the text, then count both words
local text = io.open(arg[1] .. "/log.txt"):read("*a"):lower()
local n = 0
for _, word in ipairs({ "timeout", "refused" }) do
  for _ in text:gmatch(word) do
    n = n + 1
  end
end
print(n)
