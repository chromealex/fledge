-- Sorts a million people by score, then by name.
-- table.sort is not stable, so equal keys keep their order through the position.
local function next(x) -- x * 1103515245 + 12345 modulo 2^31, exact in LuaJIT numbers too
  return ((x * 16838 % 32768) * 65536 + x * 20077 + 12345) % 2147483648
end

local function check(people)
  local h = 0
  for _, p in ipairs(people) do
    h = (h * 31 + p.id) % 1000000007
  end
  return h
end

local function number(people)
  for i, p in ipairs(people) do
    p.pos = i
  end
end

local people = {}
local x = 42
for i = 0, 999999 do
  x = next(x)
  people[i + 1] = { id = i, score = math.floor(x / 1024) % 100000, name = "user" .. x % 900000 }
end
number(people)
table.sort(people, function(a, b)
  if a.score ~= b.score then
    return a.score > b.score
  end
  return a.pos < b.pos
end)
print(check(people))
number(people)
table.sort(people, function(a, b)
  if a.name ~= b.name then
    return a.name < b.name
  end
  return a.pos < b.pos
end)
print(check(people))
