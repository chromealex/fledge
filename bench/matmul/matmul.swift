// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    let n = 800
    let a = (0..<n * n).map { Double($0 % 7) }
    let b = (0..<n * n).map { Double($0 % 5) }
    var c = [Double](repeating: 0, count: n * n)
    for i in 0..<n {
        for k in 0..<n {
            let x = a[i * n + k]
            for j in 0..<n {
                c[i * n + j] += x * b[k * n + j]
            }
        }
    }
    print(Int64(c.reduce(0, +)))
}

main()
