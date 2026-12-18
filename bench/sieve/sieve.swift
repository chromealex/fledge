// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    let n: Int32 = 50_000_000
    var composite = [Bool](repeating: false, count: Int(n) + 1)
    var count: Int32 = 0
    for i in 2...n {
        if !composite[Int(i)] {
            count += 1
            var j = Int64(i) * Int64(i)
            while j <= Int64(n) {
                composite[Int(j)] = true
                j += Int64(i)
            }
        }
    }
    print(count)
}

main()
