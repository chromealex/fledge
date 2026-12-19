-- The game-script workloads of bench/embed (README.md there), the same as game.fdg.
-- Portable between Lua 5.5 and LuaJIT (5.1): no // and no & operators.
local hp, c_hp, pos_x, pos_z, target_x, target_z, set_pos, log_len = hp, c_hp, pos_x, pos_z, target_x, target_z, set_pos, log_len
local sqrt, min, floor = math.sqrt, math.min, math.floor

function calls(n)
  local s = 0
  for i = 0, n - 1 do s = s + hp(i % 1024) end
  return s
end
c_calls = calls

function add1(x) return x + 1 end

function update(n, dt)
  for id = 0, n - 1 do
    local x, z = pos_x(id), pos_z(id)
    local dx, dz = target_x(id) - x, target_z(id) - z
    local d = sqrt(dx * dx + dz * dz)
    if d > 0.01 then
      local step = min(d, 3.0 * dt)
      set_pos(id, x + dx / d * step, z + dz / d * step)
    end
  end
end

function on_event(kind, unit, amount)
  if kind == "damage" then return amount
  elseif kind == "unit_died" then return log_len("unit " .. unit .. " died")
  elseif kind == "spawn" then return 1 end
  return 0
end

-- f and g are tables 1..4096 that the script keeps
local W = 64
local N = W * W
function diffuse(f, g)
  for i = 1, N do
    local s = f[i] * 4
    if i > 1 then s = s + f[i - 1] end
    if i < N then s = s + f[i + 1] end
    if i > W then s = s + f[i - W] end
    if i + W <= N then s = s + f[i + W] end
    g[i] = floor(s / 8)
  end
end

local F, G = {}, {}
function field_init() for i = 1, N do F[i] = (i * 7919) % 1000; G[i] = 0 end end
function field_tick() diffuse(F, G); F, G = G, F end
function field_sum() local s = 0 for i = 1, N do s = s + F[i] end return s end
