-- Writes 4 million u32 (little endian) and f64 (big endian) numbers as bytes, then reads them back.
local pack, unpack, n = string.pack, string.unpack, 4000000
local parts = {}
for i = 0, n - 1 do
    parts[#parts + 1] = pack("<I4>d", (i * 2654435761) & 0xFFFFFFFF, i * 0.5)
end
local data = table.concat(parts)
local ints, floats = 0, 0.0
for k = 0, n - 1 do
    local a, b = unpack("<I4>d", data, k * 12 + 1)
    ints = ints + a
    floats = floats + b
end
print(#data)
print(ints)
print(math.floor(floats))
