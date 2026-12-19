// Set<Int32>
var s = Set<Int32>()
var x: Int64 = 1
for _ in 0..<2_000_000 {
    x = x * 48271 % 2147483647
    s.insert(Int32(x % 1_000_000))
}
var hits = 0
for _ in 0..<2_000_000 {
    x = x * 48271 % 2147483647
    if s.contains(Int32(x % 1_000_000)) { hits += 1 }
}
for _ in 0..<500_000 {
    x = x * 48271 % 2147483647
    s.remove(Int32(x % 1_000_000))
}
print(s.count, hits)
