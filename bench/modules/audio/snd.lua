-- audio workloads in Lua with plain tables of numbers (doubles, not f32); see snd.fdg.
local RATE = 44100
local function tone(freq, shape)
  local out, step, ph = {}, freq / RATE, 0.0
  for i = 1, RATE do
    local v
    if shape == 1 then v = ph < 0.5 and 1.0 or -1.0
    elseif shape == 2 then v = 2 * ph - 1
    elseif shape == 3 then v = ph < 0.5 and 4 * ph - 1 or 3 - 4 * ph
    else v = math.sin(2 * math.pi * ph) end
    out[i] = v
    ph = ph + step
    ph = ph - math.floor(ph)
  end
  return out
end
local function total(s, n)
  local t = 0.0
  for i = 1, n do t = t + s[i] end
  local x = t * 1000.0
  if x >= 0 then return math.floor(x) else return math.ceil(x) end
end
local work, n = arg[1], tonumber(arg[2])
if work == "tones" then
  local t = 0
  for i = 0, n - 1 do t = t + total(tone(100 + (i % 50) * 10, i % 4), RATE) end
  print(string.format("%.0f", t))
else
  local parts = {}
  for i = 0, 7 do parts[i] = tone(220 + i * 55, i % 4) end
  local frames, track = RATE * 60, {}
  for i = 1, frames * 2 do track[i] = 0.0 end
  for i = 0, n - 1 do
    local at = math.floor(((i % 59) + (i % 7) * 0.1) * RATE + 0.5)
    local src = parts[i % 8]
    local e = math.min(RATE, frames - at)
    for f = 1, e do
      local v = src[f] * 0.01
      local k = (at + f - 1) * 2
      track[k + 1] = track[k + 1] + v
      track[k + 2] = track[k + 2] + v
    end
  end
  for i = 1, frames * 2 do track[i] = track[i] * 0.5 end
  print(string.format("%.0f", total(track, frames * 2)))
end
