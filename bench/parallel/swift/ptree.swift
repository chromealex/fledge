// ptree: 10 binary trees of depth n built and counted with async let fork-join (forking above depth n - 8).

let n = Int(CommandLine.arguments[1])!

final class Node: Sendable {
    let left: Node?, right: Node?
    init(_ left: Node?, _ right: Node?) { self.left = left; self.right = right }
}

func build(_ d: Int) -> Node { d == 0 ? Node(nil, nil) : Node(build(d - 1), build(d - 1)) }

func count(_ t: Node) -> Int {
    guard let l = t.left, let r = t.right else { return 1 }
    return 1 + count(l) + count(r)
}

func buildPar(_ d: Int, _ k: Int) async -> Node {
    if k >= n - 8 { return build(d) }
    async let left = buildPar(d - 1, k + 1)
    let right = await buildPar(d - 1, k + 1)
    return Node(await left, right)
}

func countPar(_ t: Node, _ k: Int) async -> Int {
    guard k < n - 8, let l = t.left, let r = t.right else { return count(t) }
    async let left = countPar(l, k + 1)
    let right = await countPar(r, k + 1)
    return 1 + (await left) + right
}

var total = 0
for _ in 0..<10 {
    let tree = await buildPar(n, 0)
    total += await countPar(tree, 0)
}
print(total)
