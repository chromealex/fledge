// utree: an irregular tree, a child task per child (task group) while depth < n - 8, plain recursion below.

let n = Int(CommandLine.arguments[1])!

func fmix32(_ v: UInt32) -> UInt32 {
    var x = v
    x ^= x >> 16; x = x &* 0x85EBCA6B; x ^= x >> 13; x = x &* 0xC2B2AE35; x ^= x >> 16
    return x
}

func work(_ h: UInt32) -> UInt32 {
    var w = h
    for r in UInt32(0)..<100 { w = fmix32(w &+ r) }
    return w
}

func node(_ id: UInt32, _ k: Int) -> (nodes: Int, sum: Int) {
    let h = fmix32(id)
    var nodes = 1, sum = Int(work(h))
    if k < n {
        for c in 0..<h % 5 {
            let r = node(h &+ c &+ 1, k + 1)
            nodes += r.nodes; sum += r.sum
        }
    }
    return (nodes, sum)
}

func nodePar(_ id: UInt32, _ k: Int) async -> (nodes: Int, sum: Int) {
    if k >= n - 8 { return node(id, k) }
    let h = fmix32(id)
    return await withTaskGroup(of: (nodes: Int, sum: Int).self) { group in
        for c in 0..<h % 5 { group.addTask { await nodePar(h &+ c &+ 1, k + 1) } }
        var nodes = 1, sum = Int(work(h))
        for await r in group { nodes += r.nodes; sum += r.sum }
        return (nodes, sum)
    }
}

let r = await nodePar(1, 0)
print("nodes \(r.nodes) sum \(r.sum)")
