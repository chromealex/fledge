-- Reads a .env file of 200,000 variables by hand (Lua has no .env reader); prints their number and the total length of the values.
local env, n = {}, 0
for l in io.lines(arg[1] .. "/app.env") do
  local line = l:match("^%s*(.-)%s*$")
  if line ~= "" and line:sub(1, 1) ~= "#" then
    if line:sub(1, 7) == "export " then line = line:sub(8) end
    local k, v = line:match("^([^=]*)=(.*)$")
    k, v = k:match("^%s*(.-)%s*$"), v:match("^%s*(.-)%s*$")
    local q = v:sub(1, 1)
    if #v >= 2 and (q == '"' or q == "'") and v:sub(-1) == q then v = v:sub(2, -2) end
    if env[k] == nil then n = n + 1 end
    env[k] = v
  end
end
local total = 0
for _, v in pairs(env) do total = total + #v end
print(n .. " " .. total)
