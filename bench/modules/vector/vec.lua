-- vector workloads in Lua with a small Vec3 metatable and 4x4 arrays; see vec.fdg. Runs on Lua 5.4+ and LuaJIT.
local V3 = {}
V3.__index = V3
local function v3(x, y, z) return setmetatable({x = x, y = y, z = z}, V3) end
V3.__add = function(a, b) return v3(a.x + b.x, a.y + b.y, a.z + b.z) end
V3.__sub = function(a, b) return v3(a.x - b.x, a.y - b.y, a.z - b.z) end
function V3.scale(a, s) return v3(a.x * s, a.y * s, a.z * s) end
function V3.dot(a, b) return a.x * b.x + a.y * b.y + a.z * b.z end
function V3.cross(a, b) return v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x) end
function V3.normalize(a) local l = math.sqrt(a:dot(a)); if l == 0 then return a end return a:scale(1.0 / l) end

local function trunc(x) if x >= 0 then return math.floor(x) else return math.ceil(x) end end
local function fmt(x) return string.format("%.0f", trunc(x)) end

local function matmul(a, b)
  local r = {}
  for c = 0, 3 do
    for k = 0, 3 do
      r[c * 4 + k + 1] = a[k + 1] * b[c * 4 + 1] + a[4 + k + 1] * b[c * 4 + 2] + a[8 + k + 1] * b[c * 4 + 3] + a[12 + k + 1] * b[c * 4 + 4]
    end
  end
  return r
end
local function rotation(x, y, z, w)
  local x2, y2, z2 = x + x, y + y, z + z
  local xx, xy, xz, yy, yz, zz = x * x2, x * y2, x * z2, y * y2, y * z2, z * z2
  local wx, wy, wz = w * x2, w * y2, w * z2
  return {1 - (yy + zz), xy + wz, xz - wy, 0, xy - wz, 1 - (xx + zz), yz + wx, 0, xz + wy, yz - wx, 1 - (xx + yy), 0, 0, 0, 0, 1}
end
local function look_at(eye, target, up)
  local f = (target - eye):normalize()
  local s = f:cross(up):normalize()
  local u = s:cross(f)
  return {s.x, u.x, -f.x, 0, s.y, u.y, -f.y, 0, s.z, u.z, -f.z, 0, -s:dot(eye), -u:dot(eye), f:dot(eye), 1}
end

local function particles(n, steps)
  local pos, vel = {}, {}
  for i = 0, n - 1 do
    pos[i + 1] = v3(i * 0.001, 1.0 + i * 0.0001, -i * 0.002)
    vel[i + 1] = v3(1.0, i * 0.0003, 0.5)
  end
  local g, dt = v3(0.0, -9.81, 0.0), 0.001
  for _ = 1, steps do
    for i = 1, n do
      local v = vel[i] + g:scale(dt)
      v = v - v:normalize():scale(0.01 * dt * v:dot(v))
      local p = pos[i] + v:scale(dt)
      if p.y < 0 then p = v3(p.x, -p.y, p.z); v = v3(v.x, -v.y * 0.9, v.z) end
      vel[i], pos[i] = v, p
    end
  end
  local s = v3(0.0, 0.0, 0.0)
  for i = 1, n do s = s + pos[i] end
  print(fmt(s.x * 1000.0) .. " " .. fmt(s.y * 1000.0) .. " " .. fmt(s.z * 1000.0))
end

local function transform(n, frames)
  local pts = {}
  for i = 0, n - 1 do pts[i + 1] = v3(i * 0.0001 - 5.0, (i % 100) * 0.1 - 5.0, (i % 37) * 0.2 - 3.0) end
  local axis = v3(0.3, 1.0, 0.2):normalize()
  local t0, r0 = 1.0 / math.tan(0.5), 1.0 / (0.1 - 100.0)
  local proj = {t0 / (16.0 / 9.0), 0, 0, 0, 0, t0, 0, 0, 0, 0, (0.1 + 100.0) * r0, -1, 0, 0, 2.0 * 0.1 * 100.0 * r0, 0}
  local acc = 0.0
  for fr = 0, frames - 1 do
    local t = fr * 0.01
    local s = math.sin(t * 0.5)
    local model = matmul({1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.0, 0.0, -10.0 - t, 1}, rotation(axis.x * s, axis.y * s, axis.z * s, math.cos(t * 0.5)))
    local a = matmul(proj, matmul(look_at(v3(t, 2.0, 5.0), v3(0.0, 0.0, -10.0), v3(0.0, 1.0, 0.0)), model))
    for i = 1, n do
      local p = pts[i]
      local x = a[1] * p.x + a[5] * p.y + a[9] * p.z + a[13]
      local y = a[2] * p.x + a[6] * p.y + a[10] * p.z + a[14]
      local z = a[3] * p.x + a[7] * p.y + a[11] * p.z + a[15]
      local w = a[4] * p.x + a[8] * p.y + a[12] * p.z + a[16]
      if w ~= 1.0 and w ~= 0.0 then x, y, z = x / w, y / w, z / w end
      acc = acc + x + y + z
    end
  end
  print(fmt(acc * 1000.0))
end

local work, n, k = arg[1], tonumber(arg[2]), tonumber(arg[3])
if work == "particles" then particles(n, k) else transform(n, k) end
