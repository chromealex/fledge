// Text output: result tables and the final region report.

private const val MAX_SHOWN = 20

fun padRight(s: String, w: Int) = s + " ".repeat(w - s.length)

fun padLeft(s: String, w: Int) = " ".repeat(w - s.length) + s

// text of a cell of the result: column c of stored row r
private fun cell(res: Result, c: Int, r: Int) = if (res.isText[c]) res.texts[c][r] else res.ints[c][r].toString()

// The lines printed for the result of a statement.
fun formatResult(res: Result): List<String> {
    if (res.err.isNotEmpty()) {
        return listOf("error: ${res.err}")
    }
    if (!res.isTable) {
        return res.lines
    }
    val n = res.order.size
    val shown = minOf(n, MAX_SHOWN)
    val nc = res.names.size
    val widths = IntArray(nc) { c ->
        var w = res.names[c].length
        for (i in 0 until shown) {
            w = maxOf(w, cell(res, c, res.order[i]).length)
        }
        w
    }
    val lines = mutableListOf<String>()
    lines.add((0 until nc).joinToString(" | ") { padRight(res.names[it], widths[it]) }.trimEnd(' '))
    lines.add((0 until nc).joinToString("-+-") { "-".repeat(widths[it]) })
    for (i in 0 until shown) {
        val cells = (0 until nc).map { c ->
            val s = cell(res, c, res.order[i])
            if (res.isText[c]) padRight(s, widths[c]) else padLeft(s, widths[c])
        }
        lines.add(cells.joinToString(" | ").trimEnd(' '))
    }
    if (n > MAX_SHOWN) {
        lines.add("...")
    }
    lines.add("($n rows)")
    return lines
}

// cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
fun dollars(cents: Long): String {
    var sign = ""
    var v = cents
    if (v < 0) {
        sign = "-"
        v = -v
    }
    return "$sign${v / 100}.${(v % 100).toString().padStart(2, '0')}"
}

private fun table(db: Db, name: String) = db.tables[findTable(db, name)]

// Customers and revenue per region, computed with the table functions directly.
fun regionReport(db: Db): List<String> {
    val regions = listOf("north", "south", "east", "west", "center")
    val cities = table(db, "cities")
    val customers = table(db, "customers")
    val products = table(db, "products")
    val orders = table(db, "orders")

    // city id -> region number
    val cityRegion = HashMap<Long, Int>()
    val cId = colIndex(cities, "id")
    val cRegion = colIndex(cities, "region")
    for (r in liveRows(cities)) {
        val name = getText(cities, r, cRegion)
        for ((i, region) in regions.withIndex()) {
            if (region == name) {
                cityRegion[getInt(cities, r, cId)] = i
            }
        }
    }

    // customer id -> region number, and customers per region
    val custRegion = HashMap<Long, Int>()
    val counts = IntArray(regions.size)
    val kId = colIndex(customers, "id")
    val kCity = colIndex(customers, "city")
    for (r in liveRows(customers)) {
        val reg = cityRegion[getInt(customers, r, kCity)] ?: continue
        custRegion[getInt(customers, r, kId)] = reg
        counts[reg]++
    }

    // product id -> price
    val price = HashMap<Long, Long>()
    val pId = colIndex(products, "id")
    val pPrice = colIndex(products, "price")
    for (r in liveRows(products)) {
        price[getInt(products, r, pId)] = getInt(products, r, pPrice)
    }

    val revenue = LongArray(regions.size)
    val oCust = colIndex(orders, "cust")
    val oProduct = colIndex(orders, "product")
    val oQty = colIndex(orders, "qty")
    val oStatus = colIndex(orders, "status")
    for (r in liveRows(orders)) {
        if (getText(orders, r, oStatus) == "returned") {
            continue
        }
        val reg = custRegion[getInt(orders, r, oCust)]
        val p = price[getInt(orders, r, oProduct)]
        if (reg != null && p != null) {
            revenue[reg] += p * getInt(orders, r, oQty)
        }
    }

    val lines = mutableListOf("== report")
    for ((i, region) in regions.withIndex()) {
        lines.add("$region: customers=${counts[i]} revenue=${dollars(revenue[i])}")
    }
    return lines
}
