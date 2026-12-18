-- Runs `cat` on a 20 MB file 10 times and keeps its output (io.popen, through the shell); prints the total length.
local total = 0
for _ = 1, 10 do
  local p = io.popen("cat '" .. arg[1] .. "/big.txt'")
  total = total + #p:read("a")
  p:close()
end
print(total)
