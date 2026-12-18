func word(_ start: Int32) -> String {
    var n = start
    var s = ""
    repeat {
        s.append(Character(Unicode.Scalar(UInt8(97 + n % 26))))
        n /= 26
    } while n != 0
    return s
}

// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    var words: [String] = []
    var x: Int64 = 42
    for _ in 0..<3_000_000 {
        x = (x * 1103515245 + 12345) % 2147483648
        words.append(word(Int32((x / 64 % 300) * (x / 65536 % 300))))
    }
    let text = words.joined(separator: " ")

    var counts: [Substring: Int32] = [:]
    for w in text.split(separator: " ") {
        counts[w, default: 0] += 1
    }
    let top = counts.sorted { $0.value != $1.value ? $0.value > $1.value : $0.key < $1.key }
    print(top.count)
    for (w, n) in top.prefix(10) {
        print("\(w) \(n)")
    }
}

main()
