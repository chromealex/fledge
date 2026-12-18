-- Runs the original AIVERSE bounty.lua (path in arg[1]; lib/grid.lua next to it) on the game of bounty.txt
-- (arg[2]) with a mock of the engine, printing what bounty.c prints for the Fledge port.
local script, scenario = arg[1], arg[2]
local dir = script:match("(.*/)") or "./"
package.preload["lib.grid"] = function() return dofile(dir .. "lib/grid.lua") end
local units, handlers, everies, tick = {}, {}, {}, 0
local function g(x) return string.format("%.6g", x) end
fx = setmetatable({}, {__call = function(_, n) return tonumber(n) end})
fx.max = math.max
state = {}
function on(ev, f) handlers[ev] = f end
function every(sec, f) everies[#everies + 1] = {sec, f} end
game = {}
function game.tick() return tick end
function game.tick_rate() return 1 end
function game.message(owner, text, x, z) print(string.format("%d message %d: %s at %s %s", tick, owner, text, g(x), g(z))) end
function game.buff(h, stat, add, mul) print(string.format("%d buff %d %s %s %s", tick, h, stat, g(add), g(mul))) end
function game.give(owner, what, n) print(string.format("%d give %d %s %d", tick, owner, what, n)) end
function game.log(s) print(string.format("%d log %s", tick, s)) end
function game.order(h, what, x, z) print(string.format("%d order %d %s %s %s", tick, h, what, g(x), g(z))) end
function game.alive(h) return units[h] and units[h].alive end
function game.owner(h) return units[h].owner end
function game.type_of(h) return units[h].type end
function game.units(q)
  local out = {}
  for id = 1, #units do
    local u = units[id]
    local dx, dz = u.x - q.x, u.z - q.z
    if u.alive and u.owner == q.owner and dx * dx + dz * dz <= q.radius * q.radius then out[#out + 1] = id end
  end
  return out
end
dofile(script)
local evs, ticks = {}, 0
for line in io.lines(scenario) do
  local w = {}
  for x in line:gmatch("%S+") do w[#w + 1] = x end
  if w[1] == "unit" then units[tonumber(w[2])] = {owner = tonumber(w[3]), x = tonumber(w[4]), z = tonumber(w[5]), type = w[6], alive = true}
  elseif w[1] == "run" then ticks = tonumber(w[2])
  else evs[#evs + 1] = w end
end
handlers.start()
for t = 0, ticks do
  tick = t
  for _, w in ipairs(evs) do
    if tonumber(w[2]) == t then
      if w[1] == "place" then
        place_bounty({owner = tonumber(w[3]), x = tonumber(w[4]), z = tonumber(w[5]), args = {radius = tonumber(w[6]), reward = tonumber(w[7])}})
      elseif w[1] == "damage" then handlers.damage({source = tonumber(w[3]), unit = tonumber(w[4])})
      else
        local id = tonumber(w[3])
        local u = units[id]
        u.alive = false
        print(string.format("%d died %d", t, id))
        handlers.unit_died({unit = id, owner = u.owner, x = u.x, z = u.z})
      end
    end
  end
  for _, e in ipairs(everies) do
    if e[1] == 1 or (t > 0 and t % e[1] == 0) then e[2](t) end
  end
end
