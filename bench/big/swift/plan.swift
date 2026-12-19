// Binds names of a statement to tables and columns, checks types and picks the access path.

// An expression with columns resolved and types checked.
indirect enum Code {
    case intLit(Int)
    case textLit(String)
    case intCol(Int, Int) // slot of the table in the query, column
    case textCol(Int, Int)
    case aggVal(Int) // value of the aggregate with this number in the current group
    case neg(Code)
    case not(Code)
    case and(Code, Code)
    case or(Code, Code)
    case arith(Op, Code, Code)   // .add .. .mod
    case cmpInt(Op, Code, Code)  // .eq .. .ge
    case cmpText(Op, Code, Code)
    case contains(Code, Code)
    case starts(Code, Code)
}

struct Bound {
    var code: Code
    var isText: Bool

    static let bad = Bound(code: .intLit(0), isText: false)
}

struct AggSpec {
    var fn: AggFunc
    var arg: Code // not used by COUNT
}

// where the rows of the first table come from
struct Access {
    var useIndex = false
    var index = 0 // position in the table's indexes
    var col = 0
    var isText = false
    var keyInt = 0
    var keyText = ""
}

struct JoinPlan {
    var slot: Int      // slot of the joined table
    var col: Int       // its ON column
    var otherSlot: Int // the earlier table of the ON condition
    var otherCol: Int
    var isText: Bool
    var index: Int?    // index of the joined table on col, or nil for a temporary hash table
}

struct OutCol {
    var name: String
    var code: Code
    var isText: Bool
}

struct SortKey {
    var col: Int // output column
    var desc: Bool
}

struct Query {
    var err = ""
    var tables: [Int] = [] // positions in the database: FROM table, then the joined ones (the slots)
    var names: [String] = []
    var access = Access()
    var joins: [JoinPlan] = []
    var hasFilter = false
    var filter = Code.intLit(1)
    var group: [Code] = []
    var groupText: [Bool] = []
    var grouped = false // GROUP BY or aggregates: output rows are groups
    var aggs: [AggSpec] = []
    var outs: [OutCol] = []  // output columns; for UPDATE the new values
    var setCols: [Int] = []  // UPDATE: the column each of outs goes to
    var keys: [SortKey] = []
    var hasLimit = false
    var limit = 0
}

private struct ColPos {
    var slot: Int
    var col: Int
    var isText: Bool

    var code: Code { isText ? .textCol(slot, col) : .intCol(slot, col) }
}

private func colName(_ qual: String, _ col: String) -> String {
    qual.isEmpty ? col : "\(qual).\(col)"
}

private final class Binder {
    let src: [UInt8]
    let db: Db
    let tables: [Int]
    let names: [String]
    var visible: Int // only the first slots can be named (ON conditions)
    var aggsOk = false
    var inAgg = false
    var aggs: [AggSpec] = []
    var err = ""

    init(_ src: [UInt8], _ db: Db, _ q: Query) {
        self.src = src
        self.db = db
        tables = q.tables
        names = q.names
        visible = q.tables.count
    }

    func table(_ slot: Int) -> Table { db.tables[tables[slot]] }

    func fail(_ msg: String) {
        if err.isEmpty {
            err = msg
        }
    }

    func textOf(_ n: Node) -> String { slice(src, n.start, n.end) }

    func mismatch(_ n: Node) { fail("type mismatch in \(textOf(n))") }

    // Finds a column: table.col, or col alone if exactly one visible table has it.
    func resolve(_ qual: String, _ col: String) -> ColPos? {
        if !qual.isEmpty {
            for s in 0..<visible where names[s] == qual {
                let t = table(s)
                guard let ci = t.colIndex(col) else { break }
                return ColPos(slot: s, col: ci, isText: t.cols[ci].isText)
            }
            fail("unknown column \(colName(qual, col))")
            return nil
        }
        var found: (Int, Int)?
        var count = 0
        for s in 0..<visible {
            if let ci = table(s).colIndex(col) {
                count += 1
                if found == nil {
                    found = (s, ci)
                }
            }
        }
        if count == 0 {
            fail("unknown column \(col)")
            return nil
        }
        if count > 1 {
            fail("ambiguous column \(col)")
            return nil
        }
        let (s, ci) = found!
        return ColPos(slot: s, col: ci, isText: table(s).cols[ci].isText)
    }

    func aggregate(_ n: Node, _ fn: AggFunc, _ arg: Node?) -> Bound {
        if !aggsOk || inAgg {
            fail("aggregate not allowed here")
            return .bad
        }
        var code = Code.intLit(0)
        if let arg {
            inAgg = true
            let x = bind(arg)
            inAgg = false
            if !err.isEmpty {
                return .bad
            }
            if x.isText && fn != .count {
                mismatch(n)
                return .bad
            }
            code = x.code
        }
        aggs.append(AggSpec(fn: fn, arg: code))
        return Bound(code: .aggVal(aggs.count - 1), isText: false)
    }

    func binary(_ n: Node, _ op: Op, _ l: Bound, _ r: Bound) -> Bound {
        if op == .contains || op == .starts {
            if !l.isText || !r.isText {
                mismatch(n)
                return .bad
            }
            return Bound(code: op == .contains ? .contains(l.code, r.code) : .starts(l.code, r.code), isText: false)
        }
        if op.rawValue >= Op.eq.rawValue && op.rawValue <= Op.ge.rawValue {
            if l.isText != r.isText {
                mismatch(n)
                return .bad
            }
            return Bound(code: l.isText ? .cmpText(op, l.code, r.code) : .cmpInt(op, l.code, r.code), isText: false)
        }
        // arithmetic, AND, OR: integers only
        if l.isText || r.isText {
            mismatch(n)
            return .bad
        }
        switch op {
        case .and: return Bound(code: .and(l.code, r.code), isText: false)
        case .or: return Bound(code: .or(l.code, r.code), isText: false)
        default: return Bound(code: .arith(op, l.code, r.code), isText: false)
        }
    }

    // Binds an expression; on an error err is set and the result is a placeholder.
    func bind(_ n: Node) -> Bound {
        if !err.isEmpty {
            return .bad
        }
        switch n.e {
        case .num(let v):
            return Bound(code: .intLit(v), isText: false)
        case .str(let s):
            return Bound(code: .textLit(s), isText: true)
        case .col(let t, let c):
            guard let p = resolve(t, c) else { return .bad }
            return Bound(code: p.code, isText: p.isText)
        case .unary(let op, let a):
            let x = bind(a)
            if !err.isEmpty {
                return .bad
            }
            if x.isText {
                mismatch(n)
                return .bad
            }
            return Bound(code: op == .neg ? .neg(x.code) : .not(x.code), isText: false)
        case .binary(let op, let a, let c):
            let l = bind(a)
            let r = bind(c)
            if !err.isEmpty {
                return .bad
            }
            return binary(n, op, l, r)
        case .agg(let f, let a):
            return aggregate(n, f, a)
        case .countStar:
            return aggregate(n, .count, nil)
        }
    }

    // Binds a WHERE condition, which must be an integer.
    func bindCond(_ n: Node) -> Code {
        aggsOk = false
        let x = bind(n)
        if err.isEmpty && x.isText {
            mismatch(n)
        }
        return x.code
    }
}

private func addTable(_ q: inout Query, _ db: Db, _ name: String) -> Bool {
    guard let at = db.findTable(name) else {
        q.err = "unknown table \(name)"
        return false
    }
    q.tables.append(at)
    q.names.append(name)
    return true
}

// ---- access path ----

// the conjuncts of a chain of AND, in source order
private func conjuncts(_ n: Node, _ out: inout [Node]) {
    if case .binary(.and, let a, let c) = n.e {
        conjuncts(a, &out)
        conjuncts(c, &out)
        return
    }
    out.append(n)
}

// Uses an index for "col = literal" when col is an indexed column of the first table.
private func tryIndex(_ b: Binder, _ q: inout Query, _ col: Node, _ lit: Node) -> Bool {
    guard case .col(let qual, let name) = col.e else { return false }
    var keyInt = 0
    var keyText = ""
    switch lit.e {
    case .num(let v): keyInt = v
    case .str(let s): keyText = s
    default: return false
    }
    guard let p = b.resolve(qual, name), p.slot == 0 else { return false }
    guard let at = b.table(0).findIndex(p.col) else { return false }
    q.access = Access(useIndex: true, index: at, col: p.col, isText: p.isText, keyInt: keyInt, keyText: keyText)
    return true
}

private func chooseAccess(_ b: Binder, _ q: inout Query, _ hasWhere: Bool, _ cond: Node) {
    if !hasWhere {
        return
    }
    var parts: [Node] = []
    conjuncts(cond, &parts)
    for n in parts {
        if case .binary(.eq, let a, let c) = n.e, tryIndex(b, &q, a, c) || tryIndex(b, &q, c, a) {
            return
        }
    }
}

// ---- statements ----

private func planJoin(_ b: Binder, _ q: inout Query, _ k: Int, _ j: Join) {
    let slot = k + 1
    b.visible = slot + 1
    b.aggsOk = false
    var (lq, lc, rq, rc) = ("", "", "", "")
    var rightText = ""
    if case .binary(_, let l, let r) = j.cond.e {
        if case .col(let t, let c) = l.e {
            (lq, lc) = (t, c)
        }
        if case .col(let t, let c) = r.e {
            (rq, rc) = (t, c)
        }
        rightText = b.textOf(r)
    }
    guard let lp = b.resolve(lq, lc), let rp = b.resolve(rq, rc) else { return }
    var mine = lp
    var other = rp
    if rp.slot == slot && lp.slot < slot {
        mine = rp
        other = lp
    } else if !(lp.slot == slot && rp.slot < slot) {
        b.fail("unknown column \(rightText)")
        return
    }
    if mine.isText != other.isText {
        b.mismatch(j.cond)
        return
    }
    q.joins.append(JoinPlan(slot: slot, col: mine.col, otherSlot: other.slot, otherCol: other.col,
                            isText: mine.isText, index: b.table(slot).findIndex(mine.col)))
}

private func planOrder(_ q: inout Query, _ s: Select) {
    for o in s.order {
        let col: Int?
        if o.name.isEmpty {
            col = o.position >= 1 && o.position <= q.outs.count ? o.position - 1 : nil
        } else {
            col = q.outs.firstIndex { $0.name == o.name }
        }
        guard let col else {
            q.err = o.name.isEmpty ? "unknown column \(o.position)" : "unknown column \(o.name)"
            return
        }
        q.keys.append(SortKey(col: col, desc: o.desc))
    }
}

// Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
func planSelect(_ db: Db, _ s: Select, _ src: [UInt8]) -> Query {
    var q = Query()
    if !addTable(&q, db, s.table) {
        return q
    }
    for j in s.joins where !addTable(&q, db, j.table) {
        return q
    }
    let b = Binder(src, db, q)
    if s.star {
        for slot in 0..<q.tables.count {
            let t = db.tables[q.tables[slot]]
            for (ci, c) in t.cols.enumerated() {
                let p = ColPos(slot: slot, col: ci, isText: c.isText)
                q.outs.append(OutCol(name: "\(t.name).\(c.name)", code: p.code, isText: p.isText))
            }
        }
    } else {
        for it in s.items {
            b.aggsOk = true
            let x = b.bind(it.expr)
            q.outs.append(OutCol(name: it.alias.isEmpty ? it.text : it.alias, code: x.code, isText: x.isText))
        }
    }
    for (k, j) in s.joins.enumerated() where b.err.isEmpty {
        planJoin(b, &q, k, j)
    }
    b.visible = q.tables.count
    if s.hasWhere {
        q.hasFilter = true
        q.filter = b.bindCond(s.cond)
    }
    for g in s.group {
        b.aggsOk = false
        let x = b.bind(g)
        q.group.append(x.code)
        q.groupText.append(x.isText)
    }
    if !b.err.isEmpty {
        q.err = b.err
        return q
    }
    q.aggs = b.aggs
    q.grouped = !q.group.isEmpty || !q.aggs.isEmpty
    planOrder(&q, s)
    if !q.err.isEmpty {
        return q
    }
    q.hasLimit = s.hasLimit
    q.limit = s.limit
    chooseAccess(b, &q, s.hasWhere, s.cond)
    return q
}

// Plans UPDATE: outs[i] is the new value of column setCols[i].
func planUpdate(_ db: Db, _ u: Update, _ src: [UInt8]) -> Query {
    var q = Query()
    if !addTable(&q, db, u.table) {
        return q
    }
    let b = Binder(src, db, q)
    let t = db.tables[q.tables[0]]
    for a in u.sets {
        guard let ci = t.colIndex(a.col) else {
            b.fail("unknown column \(a.col)")
            break
        }
        b.aggsOk = false
        let x = b.bind(a.expr)
        if b.err.isEmpty && x.isText != t.cols[ci].isText {
            b.mismatch(a.expr)
        }
        q.outs.append(OutCol(name: a.col, code: x.code, isText: x.isText))
        q.setCols.append(ci)
    }
    if u.hasWhere {
        q.hasFilter = true
        q.filter = b.bindCond(u.cond)
    }
    if !b.err.isEmpty {
        q.err = b.err
        return q
    }
    chooseAccess(b, &q, u.hasWhere, u.cond)
    return q
}

func planDelete(_ db: Db, _ d: Delete, _ src: [UInt8]) -> Query {
    var q = Query()
    if !addTable(&q, db, d.table) {
        return q
    }
    let b = Binder(src, db, q)
    if d.hasWhere {
        q.hasFilter = true
        q.filter = b.bindCond(d.cond)
    }
    if !b.err.isEmpty {
        q.err = b.err
        return q
    }
    chooseAccess(b, &q, d.hasWhere, d.cond)
    return q
}

// The lines EXPLAIN prints.
func explain(_ db: Db, _ q: Query) -> [String] {
    var lines: [String] = []
    let t = db.tables[q.tables[0]]
    if q.access.useIndex {
        let value = q.access.isText ? "'\(q.access.keyText)'" : String(q.access.keyInt)
        lines.append("index \(t.name).\(t.cols[q.access.col].name) = \(value)")
    } else {
        lines.append("scan \(t.name)")
    }
    for j in q.joins {
        let jt = db.tables[q.tables[j.slot]]
        let how = j.index != nil ? "index" : "hash"
        lines.append("join \(jt.name) by \(how) \(jt.name).\(jt.cols[j.col].name)")
    }
    if q.hasFilter {
        lines.append("filter")
    }
    if !q.group.isEmpty {
        lines.append("group by \(q.group.count) columns")
    } else if !q.aggs.isEmpty {
        lines.append("aggregate")
    }
    if !q.keys.isEmpty {
        lines.append("sort by \(q.keys.count) keys")
    }
    if q.hasLimit {
        lines.append("limit \(q.limit)")
    }
    return lines
}
