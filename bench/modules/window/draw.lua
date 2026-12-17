-- window workloads in Lua on a table of RGBA bytes, with the same drawing rules as Fledge's; see draw.fdg.
-- Runs on Lua 5.4+ and LuaJIT.
local W, H = 1280, 720
local px = {}
for i = 1, W * H * 4 do px[i] = 0 end
local floor = math.floor

local function rgb(c) return floor(c / 65536) % 256, floor(c / 256) % 256, c % 256 end
local function rect(x, y, rw, rh, c)
  local x0, y0, x1, y1 = math.max(x, 0), math.max(y, 0), math.min(x + rw, W), math.min(y + rh, H)
  if x0 >= x1 or y0 >= y1 then return end
  local r, g, b = rgb(c)
  for row = y0, y1 - 1 do
    local i = (row * W + x0) * 4
    for _ = x0, x1 - 1 do
      px[i + 1], px[i + 2], px[i + 3], px[i + 4] = r, g, b, 255
      i = i + 4
    end
  end
end
local function line(x0, y0, x1, y1, c)
  local dx, dy = math.abs(x1 - x0), -math.abs(y1 - y0)
  local sx, sy = x0 < x1 and 1 or -1, y0 < y1 and 1 or -1
  local e = dx + dy
  local r, g, b = rgb(c)
  while true do
    if x0 >= 0 and y0 >= 0 and x0 < W and y0 < H then
      local i = (y0 * W + x0) * 4
      px[i + 1], px[i + 2], px[i + 3], px[i + 4] = r, g, b, 255
    end
    if x0 == x1 and y0 == y1 then break end
    local e2 = 2 * e
    if e2 >= dy then e = e + dy; x0 = x0 + sx end
    if e2 <= dx then e = e + dx; y0 = y0 + sy end
  end
end
local function circle(cx, cy, r, c)
  for dy = -r, r do
    local dx = 0
    while (dx + 1) * (dx + 1) + dy * dy <= r * r do dx = dx + 1 end
    if cy + dy >= 0 and cy + dy < H then rect(cx - dx, cy + dy, 2 * dx + 1, 1, c) end
  end
end
local function blit(src, sw, sh, x, y)
  for sy = 0, sh - 1 do
    if y + sy >= 0 and y + sy < H then
      for sx = 0, sw - 1 do
        if x + sx >= 0 and x + sx < W then
          local s, d = (sy * sw + sx) * 4, ((y + sy) * W + x + sx) * 4
          local a = src[s + 4]
          local na = 255 - a
          if a == 255 then
            px[d + 1], px[d + 2], px[d + 3], px[d + 4] = src[s + 1], src[s + 2], src[s + 3], a
          elseif a > 0 then
            for k = 1, 3 do px[d + k] = floor((src[s + k] * a + px[d + k] * na + 127) / 255) end
            px[d + 4] = a + floor((px[d + 4] * na + 127) / 255)
          end
        end
      end
    end
  end
end

local work, frames = arg[1], tonumber(arg[2])
local sprite = {}
for y = 0, 31 do
  for x = 0, 31 do
    local i = (y * 32 + x) * 4
    sprite[i + 1], sprite[i + 2], sprite[i + 3], sprite[i + 4] = x * 8, y * 8, 0x80, (x + y) * 4
  end
end
for f = 0, frames - 1 do
  rect(0, 0, W, H, 0x102030)
  if work == "shapes" then
    for i = 0, 299 do rect((i * 37 + f * 3) % 1300 - 20, (i * 53 + f) % 740 - 20, 10 + i % 90, 8 + i % 60, i * 0x10101 + f) end
    for i = 0, 99 do line((i * 13 + f) % 1280, (i * 7) % 720, (i * 29 + 400) % 1280, (i * 31 + f * 2) % 720, 0xFFFFFF - i) end
    for i = 0, 49 do circle((i * 97 + f * 5) % 1280, (i * 61 + f) % 720, 5 + i % 30, 0x00FF00 + i * 3) end
  else
    for i = 0, 399 do blit(sprite, 32, 32, (i * 41 + f * 7) % 1300 - 16, (i * 23 + f * 3) % 740 - 16) end
  end
end
local s = 0
for i = 1, W * H * 4 do s = (s * 31 + px[i]) % 1099511627776 end
print(string.format("%.0f", s))
