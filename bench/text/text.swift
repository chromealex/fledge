// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    var csv = ""
    var x: Int64 = 42
    for i in 0..<1_000_000 {
        x = (x * 1103515245 + 12345) % 2147483648
        csv += "\(i),item\(x % 5000),\(x / 5000 % 1000)\n"
    }
    print(csv.utf8.count)

    var total: Int32 = 0
    var out: [String] = []
    for line in csv.split(separator: "\n") {
        let cells = line.split(separator: ",", omittingEmptySubsequences: false)
        let price = Int32(cells[2])!
        if price >= 100 {
            total += price
            out.append(cells[1].uppercased() + "=" + cells[2])
        }
    }
    let result = out.joined(separator: ";")
    print(total)
    print(result.utf8.count)
    print(result.prefix(60))
}

main()
