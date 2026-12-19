// Deque<Int32> from swift-collections
import DequeModule

var d = Deque<Int32>()
var sum: Int64 = 0
for i in Int32(0)..<10_000_000 {
    d.append(i)
    if i % 3 == 0 { d.prepend(i) }
    if i % 2 == 0 { sum += Int64(d.popFirst() ?? 0) }
    if i % 5 == 0 { sum += Int64(d.popLast() ?? 0) }
}
print(d.count, sum)
