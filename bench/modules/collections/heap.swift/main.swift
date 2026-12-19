// Heap<Int32> from swift-collections (a min-max heap)
import HeapModule

var h = Heap<Int32>()
var x: Int64 = 1
var sum: Int64 = 0
for i in 0..<2_000_000 {
    x = x * 48271 % 2147483647
    h.insert(Int32(x % 1_000_000_000))
    if i % 2 == 1 { sum += Int64(h.popMin() ?? 0) }
}
var prev: Int32 = -1
var sorted = true
while let v = h.popMin() {
    if v < prev { sorted = false }
    prev = v
    sum += Int64(v)
}
print(sum, sorted)
