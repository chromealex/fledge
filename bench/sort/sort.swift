struct Person {
    let id: Int32
    let score: Int32
    let name: String
}

func check(_ people: [Person]) -> Int64 {
    people.reduce(0) { h, p in (h * 31 + Int64(p.id)) % 1000000007 }
}

// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    var people: [Person] = []
    var x: Int64 = 42
    for id in Int32(0)..<1_000_000 {
        x = (x * 1103515245 + 12345) % 2147483648
        people.append(Person(id: id, score: Int32(x / 1024 % 100000), name: "user\(x % 900000)"))
    }
    // sort(by:) is stable in Swift 5 and later
    people.sort { $0.score > $1.score }
    print(check(people))
    people.sort { $0.name < $1.name }
    print(check(people))
}

main()
