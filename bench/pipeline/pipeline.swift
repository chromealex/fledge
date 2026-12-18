// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    let xs = (0..<5_000_000).map { Int32(Int64($0) * 7919 % 1000003) }
    var total: Int64 = 0
    for r in Int32(1)..<21 {
        let low = r * 40000
        total += xs.lazy.filter { $0 > low }.map { Int64($0 * r % 1000) }.reduce(0, +)
    }
    print(total)
}

main()
