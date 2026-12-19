// Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.

// The result of one statement.
struct Result {
    var err = ""          // "" when the statement worked
    var isTable = false   // SELECT: names, columns and order are set; else lines
    var lines: [String] = []
    var names: [String] = []
    var isText: [Bool] = []
    var ints: [[Int]] = []     // per output column, used for integer columns
    var texts: [[String]] = [] // per output column, used for text columns
    var order: [Int] = []      // the rows of the result, after ORDER BY and LIMIT

    var rowCount: Int { order.count }

    static func error(_ msg: String) -> Result { Result(err: msg) }
    static func message(_ line: String) -> Result { Result(lines: [line]) }
}

// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
private struct Ctx {
    var tables: [Table]
    var rows: [Int]  // combinations, one row number per table, one after the other
    var base: Int? = 0 // where the current combination starts in rows
    var aggs: [Int] = []
    var aggBase = 0

    init(_ db: Db, _ q: Query, _ rows: [Int]) {
        tables = q.tables.map { db.tables[$0] }
        self.rows = rows
    }
}

// ---- expressions ----

private func flag(_ b: Bool) -> Int { b ? 1 : 0 }

private func arith(_ op: Op, _ a: Int, _ b: Int) -> Int {
    switch op {
    case .add: return a + b
    case .sub: return a - b
    case .mul: return a * b
    case .div: return b == 0 ? 0 : a / b
    default: return b == 0 ? 0 : a % b
    }
}

// -1, 0 or 1 as a is less than, equal to or greater than b
private func compare<T: Comparable>(_ a: T, _ b: T) -> Int {
    a < b ? -1 : (a == b ? 0 : 1)
}

private func testCmp(_ op: Op, _ c: Int) -> Int {
    switch op {
    case .eq: return flag(c == 0)
    case .ne: return flag(c != 0)
    case .lt: return flag(c < 0)
    case .le: return flag(c <= 0)
    case .gt: return flag(c > 0)
    default: return flag(c >= 0)
    }
}

private func evalInt(_ c: Code, _ x: Ctx) -> Int {
    switch c {
    case .intLit(let v):
        return v
    case .intCol(let slot, let col):
        guard let base = x.base else { return 0 }
        return x.tables[slot].cols[col].ints[x.rows[base + slot]]
    case .aggVal(let i):
        return x.aggs[x.aggBase + i]
    case .neg(let a):
        return -evalInt(a, x)
    case .not(let a):
        return flag(evalInt(a, x) == 0)
    case .and(let a, let b):
        return flag(evalInt(a, x) != 0 && evalInt(b, x) != 0)
    case .or(let a, let b):
        return flag(evalInt(a, x) != 0 || evalInt(b, x) != 0)
    case .arith(let op, let a, let b):
        return arith(op, evalInt(a, x), evalInt(b, x))
    case .cmpInt(let op, let a, let b):
        return testCmp(op, compare(evalInt(a, x), evalInt(b, x)))
    case .cmpText(let op, let a, let b):
        return testCmp(op, compare(evalText(a, x), evalText(b, x)))
    case .contains(let a, let b):
        return flag(evalText(a, x).contains(evalText(b, x)))
    case .starts(let a, let b):
        return flag(evalText(a, x).hasPrefix(evalText(b, x)))
    default:
        return 0
    }
}

private func evalText(_ c: Code, _ x: Ctx) -> String {
    switch c {
    case .textLit(let s):
        return s
    case .textCol(let slot, let col):
        guard let base = x.base else { return "" }
        return x.tables[slot].cols[col].texts[x.rows[base + slot]]
    default:
        return ""
    }
}

// ---- rows ----

// rows of the first table: the rows of the chosen index key, or all live rows
private func candidates(_ db: Db, _ q: Query) -> [Int] {
    let t = db.tables[q.tables[0]]
    if !q.access.useIndex {
        return t.liveRows()
    }
    let ix = t.indexes[q.access.index]
    return q.access.isText ? ix.rows(of: q.access.keyText) : ix.rows(of: q.access.keyInt)
}

// Extends every combination of width w by the matching rows of the joined table.
private func join(_ db: Db, _ q: Query, _ rows: [Int], _ w: Int, _ j: JoinPlan) -> [Int] {
    let t = db.tables[q.tables[j.slot]]
    // built even when the table has an index, as the Fledge version does
    let built = t.buildIndex(j.col)
    let ix = j.index.map { t.indexes[$0] } ?? built
    let other = db.tables[q.tables[j.otherSlot]].cols[j.otherCol]
    var out: [Int] = []
    for c in 0..<rows.count / w {
        let base = c * w
        let row = rows[base + j.otherSlot]
        let matches = j.isText ? ix.rows(of: other.texts[row]) : ix.rows(of: other.ints[row])
        for m in matches {
            out.append(contentsOf: rows[base..<base + w])
            out.append(m)
        }
    }
    return out
}

// Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
private func matchingRows(_ db: Db, _ q: Query) -> [Int] {
    let rows = candidates(db, q)
    if !q.hasFilter {
        return rows
    }
    var x = Ctx(db, q, rows)
    var out: [Int] = []
    for (i, row) in rows.enumerated() {
        x.base = i
        if evalInt(q.filter, x) != 0 {
            out.append(row)
        }
    }
    return out
}

// ---- SELECT ----

private func addColumns(_ q: Query, _ r: inout Result) {
    r.isTable = true
    for o in q.outs {
        r.names.append(o.name)
        r.isText.append(o.isText)
        r.ints.append([])
        r.texts.append([])
    }
}

private func emitRow(_ q: Query, _ r: inout Result, _ x: Ctx) {
    for (i, o) in q.outs.enumerated() {
        if o.isText {
            r.texts[i].append(evalText(o.code, x))
        } else {
            r.ints[i].append(evalInt(o.code, x))
        }
    }
}

// the GROUP BY values of the current combination as one text
private func groupKey(_ q: Query, _ x: Ctx) -> String {
    var key = ""
    for (i, g) in q.group.enumerated() {
        if q.groupText[i] {
            let s = evalText(g, x)
            key += "\(s.utf8.count):\(s);"
        } else {
            key += "\(evalInt(g, x));"
        }
    }
    return key
}

// Groups the combinations at bases and emits one output row per group; returns the number of groups.
private func grouped(_ q: Query, _ r: inout Result, _ x: inout Ctx, _ bases: [Int]) -> Int {
    let na = q.aggs.count
    var firsts: [Int?] = []
    var ids: [String: Int] = [:]
    var cnt: [Int] = []
    var total: [Int] = []
    var low: [Int] = []
    var high: [Int] = []
    func grow() {
        let zeros = [Int](repeating: 0, count: na)
        cnt += zeros
        total += zeros
        low += zeros
        high += zeros
    }
    if q.group.isEmpty {
        firsts.append(bases.first)
        grow()
    }
    for b in bases {
        x.base = b
        var g = 0
        if !q.group.isEmpty {
            let key = groupKey(q, x)
            if let at = ids[key] {
                g = at
            } else {
                g = firsts.count
                ids[key] = g
                firsts.append(b)
                grow()
            }
        }
        for (a, spec) in q.aggs.enumerated() {
            let at = g * na + a
            cnt[at] += 1
            if spec.fn != .count {
                let v = evalInt(spec.arg, x)
                total[at] += v
                if cnt[at] == 1 || v < low[at] {
                    low[at] = v
                }
                if cnt[at] == 1 || v > high[at] {
                    high[at] = v
                }
            }
        }
    }
    var values: [Int] = []
    values.reserveCapacity(cnt.count)
    for at in 0..<cnt.count {
        switch q.aggs[at % na].fn {
        case .count: values.append(cnt[at])
        case .sum: values.append(total[at])
        case .min: values.append(low[at])
        case .max: values.append(high[at])
        case .avg: values.append(cnt[at] > 0 ? total[at] / cnt[at] : 0)
        }
    }
    x.aggs = values
    for (g, first) in firsts.enumerated() {
        x.base = first
        x.aggBase = g * na
        emitRow(q, &r, x)
    }
    return firsts.count
}

// the order of output rows a and b by the sort keys (negative when a comes first)
private func compareRows(_ r: Result, _ keys: [SortKey], _ a: Int, _ b: Int) -> Int {
    for k in keys {
        let c = r.isText[k.col] ? compare(r.texts[k.col][a], r.texts[k.col][b])
            : compare(r.ints[k.col][a], r.ints[k.col][b])
        if c != 0 {
            return k.desc ? -c : c
        }
    }
    return 0
}

func runSelect(_ db: Db, _ q: Query) -> Result {
    var r = Result()
    addColumns(q, &r)
    var rows = candidates(db, q)
    var w = 1
    for j in q.joins {
        rows = join(db, q, rows, w, j)
        w += 1
    }
    var x = Ctx(db, q, rows)
    var bases: [Int] = []
    for c in 0..<rows.count / w {
        x.base = c * w
        if !q.hasFilter || evalInt(q.filter, x) != 0 {
            bases.append(c * w)
        }
    }
    let n: Int
    if q.grouped {
        n = grouped(q, &r, &x, bases)
    } else {
        for b in bases {
            x.base = b
            emitRow(q, &r, x)
        }
        n = bases.count
    }
    var order = Array(0..<n)
    if !q.keys.isEmpty {
        // stable: equal rows keep their order
        order.sort { a, b in
            let c = compareRows(r, q.keys, a, b)
            return c != 0 ? c < 0 : a < b
        }
    }
    if q.hasLimit && n > q.limit {
        order.removeLast(n - Swift.max(q.limit, 0))
    }
    r.order = order
    return r
}

// ---- changes ----

private func insert(_ db: Db, _ ins: Insert, _ src: [UInt8]) -> Result {
    guard let at = db.findTable(ins.table) else {
        return .error("unknown table \(ins.table)")
    }
    let t = db.tables[at]
    let n = t.cols.count
    if ins.values.count != n {
        return .error("wrong number of values")
    }
    var ints = [Int](repeating: 0, count: n)
    var texts = [String](repeating: "", count: n)
    for (i, v) in ins.values.enumerated() {
        var ok = false
        switch v.e {
        case .num(let k):
            ints[i] = k
            ok = !t.cols[i].isText
        case .str(let s):
            texts[i] = s
            ok = t.cols[i].isText
        default:
            break
        }
        if !ok {
            return .error("type mismatch in \(slice(src, v.start, v.end))")
        }
    }
    t.addRow(ints, texts)
    return .message("(1 rows inserted)")
}

private func update(_ db: Db, _ q: Query) -> Result {
    let rows = matchingRows(db, q)
    let ns = q.outs.count
    var ints = [Int](repeating: 0, count: ns)
    var texts = [String](repeating: "", count: ns)
    let t = db.tables[q.tables[0]]
    for row in rows {
        // all new values from the old row first
        let x = Ctx(db, q, [row])
        for (i, o) in q.outs.enumerated() {
            if o.isText {
                texts[i] = evalText(o.code, x)
            } else {
                ints[i] = evalInt(o.code, x)
            }
        }
        for (i, o) in q.outs.enumerated() {
            if o.isText {
                t.setText(row, q.setCols[i], texts[i])
            } else {
                t.setInt(row, q.setCols[i], ints[i])
            }
        }
    }
    return .message("(\(rows.count) rows updated)")
}

private func delete(_ db: Db, _ q: Query) -> Result {
    let rows = matchingRows(db, q)
    let t = db.tables[q.tables[0]]
    for row in rows {
        t.deleteRow(row)
    }
    return .message("(\(rows.count) rows deleted)")
}

private func createIndex(_ db: Db, _ c: CreateIndex) -> Result {
    guard let at = db.findTable(c.table) else {
        return .error("unknown table \(c.table)")
    }
    let t = db.tables[at]
    guard let col = t.colIndex(c.col) else {
        return .error("unknown column \(c.col)")
    }
    if !t.createIndex(col) {
        return .error("duplicate index")
    }
    return .message("(index created)")
}

// Parses, plans and runs one statement.
func execute(_ db: Db, _ src: String) -> Result {
    let parsed = parse(src)
    if !parsed.err.isEmpty {
        return .error(parsed.err)
    }
    let bytes = Array(src.utf8)
    switch parsed.stmt {
    case .select(let s):
        let q = planSelect(db, s, bytes)
        return q.err.isEmpty ? runSelect(db, q) : .error(q.err)
    case .explain(let s):
        let q = planSelect(db, s, bytes)
        return q.err.isEmpty ? Result(lines: explain(db, q)) : .error(q.err)
    case .insert(let i):
        return insert(db, i, bytes)
    case .update(let u):
        let q = planUpdate(db, u, bytes)
        return q.err.isEmpty ? update(db, q) : .error(q.err)
    case .delete(let d):
        let q = planDelete(db, d, bytes)
        return q.err.isEmpty ? delete(db, q) : .error(q.err)
    case .index(let c):
        return createIndex(db, c)
    case .none:
        return .error("empty statement")
    }
}
