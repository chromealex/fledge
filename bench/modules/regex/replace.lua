local text = io.open(arg[1] .. "/log.txt"):read("*a")
local out = text:gsub("[%w_]+@example%.com", "<email>")
print(#out)
