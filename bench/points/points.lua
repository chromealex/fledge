-- N points {x, y, z, mass} in a table, moved K times; see points.fdg.
local function moved(p, dt) return { x = p.x + dt * p.y, y = p.y - dt * p.x, z = p.z * 0.999 + dt, mass = p.mass } end
local function weighted(p) return { x = p.x * p.mass, y = p.y * p.mass, z = p.z * p.mass, mass = p.mass } end
local function add(a, b) return { x = a.x + b.x, y = a.y + b.y, z = a.z + b.z, mass = a.mass + b.mass } end
local function dist2(a, b)
  local dx, dy, dz = a.x - b.x, a.y - b.y, a.z - b.z
  return dx * dx + dy * dy + dz * dz
end
local n = tonumber(arg[1] or "1000000")
local k = tonumber(arg[2] or "50")
local pts = {}
local s = 42
-- s * 1103515245 in parts below 2^53, so that LuaJIT's doubles stay exact
local function next(s) return ((s * 16838 % 32768) * 65536 + s * 20077 + 12345) % 2147483648 end
for i = 0, n - 1 do
  s = next(s)
  local x = (s % 20000) / 100.0 - 100.0
  s = next(s)
  local y = (s % 20000) / 100.0 - 100.0
  s = next(s)
  pts[i + 1] = { x = x, y = y, z = (s % 1000) / 100.0, mass = 1.0 + (i % 7) }
end
local near = 0
local total = { x = 0.0, y = 0.0, z = 0.0, mass = 0.0 }
for _ = 1, k do
  total = { x = 0.0, y = 0.0, z = 0.0, mass = 0.0 }
  for i = 1, n do
    local p = moved(pts[i], 0.01)
    pts[i] = p
    total = add(total, weighted(p))
  end
  local c = { x = total.x / total.mass, y = total.y / total.mass, z = total.z / total.mass, mass = total.mass }
  for i = 1, n do
    if dist2(pts[i], c) < 2500.0 then near = near + 1 end
  end
end
local function trunc(v) if v < 0 then return math.ceil(v) else return math.floor(v) end end
print(string.format("%d %d %d", near, trunc(total.x / total.mass * 1e6), trunc(total.z / total.mass * 1e6)))
