-- Call overhead of C functions through the LuaJIT FFI (LuaJIT only): `luajit calls.lua LIB add N`
local ffi = require("ffi")
ffi.cdef("int64_t add(int64_t a, int64_t b); int64_t text_len(const char *s);")
local c = ffi.load(arg[1])
local n = tonumber(arg[3])
local s = 0LL
if arg[2] == "add" then
  for i = 0, n - 1 do
    s = c.add(s, i)
  end
else
  local t = "hello, fledge"
  for _ = 1, n do
    s = s + c.text_len(t)
  end
end
print((tostring(s):gsub("LL$", "")))
