final class Tree {
    let left: Tree?
    let right: Tree?

    init(_ left: Tree?, _ right: Tree?) {
        self.left = left
        self.right = right
    }
}

func build(_ depth: Int32) -> Tree {
    depth == 0 ? Tree(nil, nil) : Tree(build(depth - 1), build(depth - 1))
}

func size(_ t: Tree) -> Int32 {
    guard let left = t.left, let right = t.right else { return 1 }
    return 1 + size(left) + size(right)
}

// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    let top: Int32 = 16
    let longLived = build(top)
    for depth in stride(from: Int32(4), through: top, by: 4) {
        let rounds: Int32 = 1 << (top - depth + 4)
        var total: Int32 = 0
        for _ in 0..<rounds {
            total += size(build(depth))
        }
        print("\(rounds) trees of depth \(depth): \(total)")
    }
    print(size(longLived))
}

main()
