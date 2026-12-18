-- Builds and walks many binary trees (the "binary trees" benchmark).
local function build(depth)
  if depth == 0 then
    return { kids = {} }
  end
  return { kids = { build(depth - 1), build(depth - 1) } }
end

local function size(t)
  if #t.kids == 0 then
    return 1
  end
  return 1 + size(t.kids[1]) + size(t.kids[2])
end

local top = 16
local long_lived = build(top)
for depth = 4, top, 4 do
  local rounds = math.floor(2 ^ (top - depth + 4))
  local total = 0
  for _ = 1, rounds do
    total = total + size(build(depth))
  end
  print(rounds .. " trees of depth " .. depth .. ": " .. total)
end
print(size(long_lived))
