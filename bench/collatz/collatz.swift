// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    let limit: Int32 = 5_000_000
    var best: Int32 = 0
    var bestN: Int32 = 0
    for i in 1..<limit {
        var n = Int64(i)
        var steps: Int32 = 0
        while n != 1 {
            n = n & 1 == 0 ? n >> 1 : 3 * n + 1
            steps += 1
        }
        if steps > best {
            best = steps
            bestN = i
        }
    }
    print(bestN)
}

main()
