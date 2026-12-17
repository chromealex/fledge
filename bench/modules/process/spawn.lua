-- Runs `echo` 1,000 times and keeps what it writes (io.popen, through the shell); prints the total length.
local total = 0
for i = 0, 999 do
  local p = io.popen("echo run " .. i)
  total = total + #p:read("a")
  p:close()
end
print(total)
