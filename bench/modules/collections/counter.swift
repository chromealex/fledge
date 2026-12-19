// Dictionary<Int32, Int32>
var c: [Int32: Int32] = [:]
var x: Int64 = 1
for _ in 0..<5_000_000 {
    x = x * 48271 % 2147483647
    c[Int32(x % 100_000), default: 0] += 1
}
let top = c.values.sorted(by: >).prefix(5)
print(([String(c.count)] + top.map(String.init)).joined(separator: " "))
