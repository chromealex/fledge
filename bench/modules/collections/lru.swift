// No LRU or linked list in the standard library: a Dictionary to slots of a doubly linked list in arrays, as in Rust and Fledge
struct Lru {
    let cap: Int
    var idx: [Int32: Int] = [:]
    var keys: [Int32] = [], vals: [Int32] = [], prev: [Int] = [], next: [Int] = []
    var head = -1, tail = -1

    mutating func unlink(_ i: Int) {
        let p = prev[i], n = next[i]
        if p >= 0 { next[p] = n } else { head = n }
        if n >= 0 { prev[n] = p } else { tail = p }
    }

    mutating func front(_ i: Int) {
        prev[i] = -1
        next[i] = head
        if head >= 0 { prev[head] = i }
        head = i
        if tail < 0 { tail = i }
    }

    mutating func get(_ k: Int32) -> Int32? {
        guard let i = idx[k] else { return nil }
        if head != i {
            unlink(i)
            front(i)
        }
        return vals[i]
    }

    mutating func put(_ k: Int32, _ v: Int32) {
        if let i = idx[k] {
            vals[i] = v
            if head != i {
                unlink(i)
                front(i)
            }
            return
        }
        if idx.count >= cap {
            let t = tail
            unlink(t)
            idx[keys[t]] = nil
            keys[t] = k
            vals[t] = v
            idx[k] = t
            front(t)
            return
        }
        let j = keys.count
        keys.append(k)
        vals.append(v)
        prev.append(-1)
        next.append(-1)
        idx[k] = j
        front(j)
    }
}

var l = Lru(cap: 50_000)
var x: Int64 = 1
var hits = 0
for i in 0..<3_000_000 {
    x = x * 48271 % 2147483647
    let k = Int32(x % 100_000)
    if l.get(k) != nil {
        hits += 1
    } else {
        l.put(k, Int32(i))
    }
}
print(l.idx.count, hits)
