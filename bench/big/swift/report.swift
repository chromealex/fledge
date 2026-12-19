// Text output: result tables and the final region report.

let maxShown = 20

func rtrim(_ s: String) -> String {
    var t = Substring(s)
    while t.last == " " {
        t.removeLast()
    }
    return String(t)
}

func padRight(_ s: String, _ w: Int) -> String {
    s + String(repeating: " ", count: w - s.utf8.count)
}

func padLeft(_ s: String, _ w: Int) -> String {
    String(repeating: " ", count: w - s.utf8.count) + s
}

// text of a cell of the result: column c of stored row r
private func cell(_ res: Result, _ c: Int, _ r: Int) -> String {
    res.isText[c] ? res.texts[c][r] : String(res.ints[c][r])
}

// The lines printed for the result of a statement.
func formatResult(_ res: Result) -> [String] {
    if !res.err.isEmpty {
        return ["error: \(res.err)"]
    }
    if !res.isTable {
        return res.lines
    }
    let n = res.order.count
    let shown = min(n, maxShown)
    let nc = res.names.count
    var widths: [Int] = []
    for c in 0..<nc {
        var w = res.names[c].utf8.count
        for i in 0..<shown {
            w = max(w, cell(res, c, res.order[i]).utf8.count)
        }
        widths.append(w)
    }
    var lines: [String] = []
    var head: [String] = []
    var rule: [String] = []
    for c in 0..<nc {
        head.append(padRight(res.names[c], widths[c]))
        rule.append(String(repeating: "-", count: widths[c]))
    }
    lines.append(rtrim(head.joined(separator: " | ")))
    lines.append(rule.joined(separator: "-+-"))
    for i in 0..<shown {
        var cells: [String] = []
        for c in 0..<nc {
            let s = cell(res, c, res.order[i])
            cells.append(res.isText[c] ? padRight(s, widths[c]) : padLeft(s, widths[c]))
        }
        lines.append(rtrim(cells.joined(separator: " | ")))
    }
    if n > maxShown {
        lines.append("...")
    }
    lines.append("(\(n) rows)")
    return lines
}

// cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
func dollars(_ cents: Int) -> String {
    let sign = cents < 0 ? "-" : ""
    let v = abs(cents)
    let c = v % 100
    return "\(sign)\(v / 100).\(c < 10 ? "0" : "")\(c)"
}

// Customers and revenue per region, computed with the table functions directly.
func regionReport(_ db: Db) -> [String] {
    let regions = ["north", "south", "east", "west", "center"]
    let table = { (name: String) in db.tables[db.findTable(name)!] }
    let cities = table("cities")
    let customers = table("customers")
    let products = table("products")
    let orders = table("orders")

    // city id -> region number
    var cityRegion: [Int: Int] = [:]
    let cId = cities.colIndex("id")!
    let cRegion = cities.colIndex("region")!
    for r in cities.liveRows() {
        let name = cities.text(r, cRegion)
        for (i, region) in regions.enumerated() where region == name {
            cityRegion[cities.int(r, cId)] = i
        }
    }

    // customer id -> region number, and customers per region
    var custRegion: [Int: Int] = [:]
    var counts = [Int](repeating: 0, count: regions.count)
    let kId = customers.colIndex("id")!
    let kCity = customers.colIndex("city")!
    for r in customers.liveRows() {
        if let reg = cityRegion[customers.int(r, kCity)] {
            custRegion[customers.int(r, kId)] = reg
            counts[reg] += 1
        }
    }

    // product id -> price
    var price: [Int: Int] = [:]
    let pId = products.colIndex("id")!
    let pPrice = products.colIndex("price")!
    for r in products.liveRows() {
        price[products.int(r, pId)] = products.int(r, pPrice)
    }

    var revenue = [Int](repeating: 0, count: regions.count)
    let oCust = orders.colIndex("cust")!
    let oProduct = orders.colIndex("product")!
    let oQty = orders.colIndex("qty")!
    let oStatus = orders.colIndex("status")!
    for r in orders.liveRows() {
        if orders.text(r, oStatus) == "returned" {
            continue
        }
        if let reg = custRegion[orders.int(r, oCust)], let p = price[orders.int(r, oProduct)] {
            revenue[reg] += p * orders.int(r, oQty)
        }
    }

    var lines = ["== report"]
    for (i, region) in regions.enumerated() {
        lines.append("\(region): customers=\(counts[i]) revenue=\(dollars(revenue[i]))")
    }
    return lines
}
