local n = 800
local a, b, c = {}, {}, {}
for i = 0, n * n - 1 do
  a[i + 1] = i % 7 + 0.0
  b[i + 1] = i % 5 + 0.0
  c[i + 1] = 0.0
end
for i = 0, n - 1 do
  for k = 0, n - 1 do
    local x = a[i * n + k + 1]
    for j = 1, n do
      c[i * n + j] = c[i * n + j] + x * b[k * n + j]
    end
  end
end
local sum = 0.0
for i = 1, n * n do
  sum = sum + c[i]
end
print(math.floor(sum))
