-- Quest log: a small game state machine with an inventory, crafting recipes and quests.
local recipes = {
  sword = { iron = 2, wood = 1 },
  shield = { wood = 3, iron = 1 },
  potion = { herb = 2, water = 1 },
}

local quests = {
  { name = "Arm yourself", needs = { "sword" }, reward = 50 },
  { name = "Brew", needs = { "potion", "potion" }, reward = 30 },
  { name = "Fortress", needs = { "shield", "sword" }, reward = 120 },
}

local Player = {}
Player.__index = Player

function Player.new(name)
  return setmetatable({ name = name, gold = 10, bag = {}, log = {} }, Player)
end

function Player:add(item, n)
  self.bag[item] = (self.bag[item] or 0) + (n or 1)
end

function Player:has(item, n)
  return (self.bag[item] or 0) >= (n or 1)
end

function Player:take(item, n)
  if not self:has(item, n) then
    error(string.format("%s lacks %d %s", self.name, n, item))
  end
  self.bag[item] = self.bag[item] - n
  if self.bag[item] == 0 then self.bag[item] = nil end
end

function Player:craft(item)
  local recipe = recipes[item]
  if recipe == nil then
    return false, "no recipe for " .. item
  end
  local names = {}
  for k in pairs(recipe) do names[#names + 1] = k end
  table.sort(names)
  for _, k in ipairs(names) do
    if not self:has(k, recipe[k]) then
      return false, "missing " .. k .. " for " .. item
    end
  end
  for _, k in ipairs(names) do self:take(k, recipe[k]) end
  self:add(item)
  table.insert(self.log, "crafted " .. item)
  return true
end

function Player:finish(quest)
  local count = {}
  for _, item in ipairs(quest.needs) do count[item] = (count[item] or 0) + 1 end
  local ok, err = pcall(function()
    for item, n in pairs(count) do
      if not self:has(item, n) then error("needs " .. n .. " " .. item, 0) end
    end
    for item, n in pairs(count) do self:take(item, n) end
  end)
  if not ok then return false, err end
  self.gold = self.gold + quest.reward
  self.log[#self.log + 1] = "finished " .. quest.name
  return true
end

local p = Player.new("Rin")
p:add("iron", 3)
p:add("wood", 4)
p:add("herb", 3)
p:add("water", 2)

for _, item in ipairs({ "sword", "potion", "potion", "shield", "bow", "sword" }) do
  local ok, err = p:craft(item)
  if not ok then print("cannot craft: " .. err) end
end

for i, q in ipairs(quests) do
  local ok, err = p:finish(q)
  if ok then
    print(string.format("quest %d %q done, gold %d", i, q.name, p.gold))
  else
    print(string.format("quest %d %q failed: %s", i, q.name, err))
  end
end

local items = {}
for k, v in pairs(p.bag) do items[#items + 1] = k .. "=" .. v end
table.sort(items)
print("bag: " .. table.concat(items, ", "))
print("log: " .. #p.log .. " entries")
for i = 1, #p.log do print(string.format("%2d %s", i, p.log[i])) end
