-- Runs the original AIVERSE engine/game/lua/victory.lua (path in arg[1]) on the matches of victory.txt (arg[2])
-- with a mock of the engine, printing what victory.c prints for the Fledge port.
local script, scenario = arg[1], arg[2]
local players, scores, total, winner, match_no, tick, mode, rules = {}, {}, 0, -1, 0, 0, "", {}
fx = setmetatable({}, {__call = function(_, n) return n end})
std = {period = {}}
raid = {active = function() return false end}
core = {PRES_ANY = 1, PRES_BUILT = 2, PRES_UNIT = 4, PRES_KEY = 8, PRES_STRUCTURE = 16, PRES_DEPLOYER = 32}
function core.victory_rules() return rules end
function core.winner() return winner end
function core.players()
  local out = {}
  for _, p in ipairs(players) do out[#out + 1] = {slot = p.slot, team = p.team, alive = p.alive} end
  return out
end
function core.is_wave_player(slot) for _, p in ipairs(players) do if p.slot == slot then return p.wave end end return false end
function core.presence(slot) for _, p in ipairs(players) do if p.slot == slot then return p.presence end end return 0 end
function core.tickets(team)
  -- the tickets of the player's team: one player per team has them in the scenarios
  for _, p in ipairs(players) do if p.team == team and p.tickets >= 0 then return p.tickets end end
  return nil
end
function core.territory(slot) for _, p in ipairs(players) do if p.slot == slot then return p.territory end end return 0 end
function core.territory_total() return total end
function core.defeat(slot)
  for _, p in ipairs(players) do if p.slot == slot then p.alive = false end end
  print(string.format("match %d tick %d: defeat %d", match_no, tick, slot))
end
function core.set_winner(t) winner = t; print(string.format("match %d tick %d: winner %d", match_no, tick, t)) end
function core.score(t) return scores[t] end
function core.wave_players() local w = {} for _, p in ipairs(players) do if p.wave then w[#w + 1] = p.slot end end return w end
function core.team_of(slot) for _, p in ipairs(players) do if p.slot == slot then return p.team end end return 0 end

local names = {[0] = false, [1] = true}
local at = {}
for line in io.lines(scenario) do
  local w = {}
  for x in line:gmatch("%S+") do w[#w + 1] = x end
  if w[1] == "match" then
    mode = w[2]
    rules = {mode = mode, team_elimination = names[tonumber(w[3])], any_key_type = names[tonumber(w[4])], key_loses = names[tonumber(w[5])],
             territory_enabled = names[tonumber(w[6])], limit_ticks = tonumber(w[7]), share = tonumber(w[8])}
    players, scores, total, winner, at = {}, {}, 0, -1, {}
    match_no = match_no + 1
    dofile(script) -- defines std.victory with this match's rules (V is read when the script loads)
  elseif w[1] == "player" then
    players[#players + 1] = {slot = tonumber(w[2]), team = tonumber(w[3]), presence = tonumber(w[4]), tickets = tonumber(w[5]),
                             territory = tonumber(w[6]), wave = w[7] == "1", alive = true}
  elseif w[1] == "score" then scores[tonumber(w[2])] = tonumber(w[3])
  elseif w[1] == "total" then total = tonumber(w[2])
  elseif w[1] == "at" then at[#at + 1] = {tick = tonumber(w[2]), slot = tonumber(w[3]), field = w[4], value = tonumber(w[5])}
  elseif w[1] == "run" then
    for t = 0, 60, 10 do
      tick = t
      for _, a in ipairs(at) do
        if a.tick == t then for _, p in ipairs(players) do if p.slot == a.slot then p[a.field] = a.value end end end
      end
      std.victory(t)
    end
    print(string.format("match %d (%s) ends: winner %d", match_no, mode, winner))
  end
end
