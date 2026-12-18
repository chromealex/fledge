-- Counts the words of a generated text and prints the most frequent ones.
-- x * 1103515245 needs 62 bits, more than a LuaJIT number holds exactly, so the
-- multiplier is split in two: 1103515245 = 16838 * 65536 + 20077.
local function next(x)
  return ((x * 16838 % 32768) * 65536 + x * 20077 + 12345) % 2147483648
end

local function word(k)
  local s = ""
  local n = k
  while true do
    s = s .. string.char(97 + n % 26)
    n = math.floor(n / 26)
    if n == 0 then
      return s
    end
  end
end

local words = {}
local x = 42
for i = 1, 3000000 do
  x = next(x)
  words[i] = word((math.floor(x / 64) % 300) * (math.floor(x / 65536) % 300))
end
local text = table.concat(words, " ")

local counts = {}
for w in text:gmatch("[^ ]+") do
  counts[w] = (counts[w] or 0) + 1
end
local top = {}
for w in pairs(counts) do
  top[#top + 1] = w
end
table.sort(top, function(a, b)
  if counts[a] ~= counts[b] then
    return counts[a] > counts[b]
  end
  return a < b
end)
print(#top)
for i = 1, 10 do
  print(top[i] .. " " .. counts[top[i]])
end
