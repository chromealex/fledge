// Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.

// ---- random numbers and words ----
struct Rng {
    private var state = 12345 // the fixed start state of the benchmark
    private let syllables = "ka lo mi ra to ne su vi de po ri an el or us ix".split(separator: " ").map(String.init)

    // next raw value, 0 .. 2^31-1
    mutating func next() -> Int {
        state = (state * 1103515245 + 12345) % 2147483648
        return state
    }

    // a value in 0 .. n-1
    mutating func rand(_ n: Int) -> Int {
        next() / 256 % n
    }

    // k random syllables, the first letter in upper case
    mutating func word(_ k: Int) -> String {
        var w = ""
        for _ in 0..<k {
            w += syllables[rand(16)]
        }
        return w.prefix(1).uppercased() + w.dropFirst()
    }

    // one item of a list of choices
    mutating func pick(_ choices: [String]) -> String {
        choices[rand(choices.count)]
    }
}

// ---- generation ----
let nCities = 40
let nCustomers = 30000
let nProducts = 3000
let nOrders = 300000

struct Dataset {
    var cities: String
    var customers: String
    var products: String
    var orders: String
}

let regions = ["north", "south", "east", "west", "center"]
let tiers = ["bronze", "silver", "gold", "platinum"]
let categories = ["books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office",
                  "pets", "beauty"]
let statuses = ["new", "paid", "shipped", "returned"]

private func cities(_ r: inout Rng) -> String {
    var lines = ["id:int,name:text,region:text,pop:int\n"]
    for i in 1..<nCities + 1 {
        let k = 2 + r.rand(2)
        let name = r.word(k)
        let region = r.pick(regions)
        let pop = 1000 + r.rand(900000)
        lines.append("\(i),\(name),\(region),\(pop)\n")
    }
    return lines.joined()
}

private func customers(_ r: inout Rng) -> String {
    var lines = ["id:int,name:text,city:int,age:int,tier:text\n"]
    for i in 1..<nCustomers + 1 {
        let first = r.word(2)
        let last = r.word(3)
        let city = 1 + r.rand(nCities)
        let age = 18 + r.rand(60)
        let t = r.pick(tiers)
        lines.append("\(i),\(first) \(last),\(city),\(age),\(t)\n")
    }
    return lines.joined()
}

private func products(_ r: inout Rng) -> String {
    var lines = ["id:int,name:text,category:text,price:int,stock:int\n"]
    for i in 1..<nProducts + 1 {
        let name = r.word(3)
        let cat = r.pick(categories)
        let price = 100 + r.rand(50000)
        let stock = r.rand(1000)
        lines.append("\(i),\(name),\(cat),\(price),\(stock)\n")
    }
    return lines.joined()
}

private func orders(_ r: inout Rng) -> String {
    var lines = ["id:int,cust:int,product:int,qty:int,day:int,status:text\n"]
    for i in 1..<nOrders + 1 {
        let cust = 1 + r.rand(nCustomers)
        let product = 1 + r.rand(nProducts)
        let qty = 1 + r.rand(10)
        let day = r.rand(365)
        let status = r.pick(statuses)
        lines.append("\(i),\(cust),\(product),\(qty),\(day),\(status)\n")
    }
    return lines.joined()
}

// all four CSV texts, generated in the fixed order cities, customers, products, orders
func generate() -> Dataset {
    var r = Rng()
    let c = cities(&r)
    let k = customers(&r)
    let p = products(&r)
    let o = orders(&r)
    return Dataset(cities: c, customers: k, products: p, orders: o)
}

// ---- CSV loading: the first line is the schema "name:type,...", type int or text ----

// parses a decimal integer with an optional leading minus sign
func parseLong(_ s: Substring) -> Int {
    var neg = false
    var v = 0
    for (i, c) in s.utf8.enumerated() {
        if i == 0 && c == UInt8(ascii: "-") {
            neg = true
        } else {
            v = v * 10 + Int(c - UInt8(ascii: "0"))
        }
    }
    return neg ? -v : v
}

// Creates a table from CSV text. Empty lines are skipped.
func load(_ name: String, _ text: String) -> Table {
    let t = Table(name: name)
    let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
    for part in lines[0].split(separator: ",", omittingEmptySubsequences: false) {
        let nt = part.split(separator: ":", omittingEmptySubsequences: false)
        t.addColumn(String(nt[0]), isText: nt[1] == "text")
    }
    let n = t.cols.count
    var ints = [Int](repeating: 0, count: n)
    var texts = [String](repeating: "", count: n)
    for line in lines.dropFirst() where !line.isEmpty {
        let fields = line.split(separator: ",", omittingEmptySubsequences: false)
        for i in 0..<n {
            if t.cols[i].isText {
                texts[i] = String(fields[i])
            } else {
                ints[i] = parseLong(fields[i])
            }
        }
        t.addRow(ints, texts)
    }
    return t
}
