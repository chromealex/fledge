-- N points as four columns x, y, z, mass, moved K times; see points.fdg.
local n = tonumber(arg[1] or "1000000")
local k = tonumber(arg[2] or "50")
local x, y, z, m = {}, {}, {}, {}
local s = 42
-- s * 1103515245 in parts below 2^53, so that LuaJIT's doubles stay exact
local function next(s) return ((s * 16838 % 32768) * 65536 + s * 20077 + 12345) % 2147483648 end
for i = 1, n do
  s = next(s)
  x[i] = (s % 20000) / 100.0 - 100.0
  s = next(s)
  y[i] = (s % 20000) / 100.0 - 100.0
  s = next(s)
  z[i] = (s % 1000) / 100.0
  m[i] = 1.0 + ((i - 1) % 7)
end
local near, sx, sz, sm = 0, 0.0, 0.0, 0.0
for _ = 1, k do
  local sy = 0.0
  sx, sz, sm = 0.0, 0.0, 0.0
  for i = 1, n do
    local x2, y2, z2 = x[i] + 0.01 * y[i], y[i] - 0.01 * x[i], z[i] * 0.999 + 0.01
    x[i], y[i], z[i] = x2, y2, z2
    sx = sx + x2 * m[i]
    sy = sy + y2 * m[i]
    sz = sz + z2 * m[i]
    sm = sm + m[i]
  end
  local cx, cy, cz = sx / sm, sy / sm, sz / sm
  for i = 1, n do
    local dx, dy, dz = x[i] - cx, y[i] - cy, z[i] - cz
    if dx * dx + dy * dy + dz * dz < 2500.0 then near = near + 1 end
  end
end
local function trunc(v) if v < 0 then return math.ceil(v) else return math.floor(v) end end
print(string.format("%d %d %d", near, trunc(sx / sm * 1e6), trunc(sz / sm * 1e6)))
