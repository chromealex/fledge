// Recursive descent parser: statement text to syntax tree.
// After the first error the parser sees only the end token, so every loop stops quickly.

struct Parsed {
    var stmt: Stmt
    var err: String // "" when the statement is valid
}

private func aggFunc(_ w: String) -> AggFunc? {
    switch w {
    case "COUNT": return .count
    case "SUM": return .sum
    case "MIN": return .min
    case "MAX": return .max
    case "AVG": return .avg
    default: return nil
    }
}

private struct Parser {
    let src: [UInt8]
    let toks: [Token]
    var pos = 0
    var err = ""

    init(_ src: String) {
        self.src = Array(src.utf8)
        toks = tokenize(src)
    }

    var peek: Token {
        err.isEmpty ? toks[pos] : toks[toks.count - 1]
    }

    // records "unexpected TOKEN at N" for the current token, unless there is an error already
    mutating func fail() {
        if err.isEmpty {
            let t = toks[pos]
            err = "unexpected \(t.text) at \(t.pos)"
        }
    }

    mutating func advance() {
        if err.isEmpty && peek.kind != .end {
            pos += 1
        }
    }

    // end of the last token taken
    var lastEnd: Int {
        pos == 0 ? 0 : toks[pos - 1].end
    }

    func isKw(_ w: String) -> Bool {
        let t = peek
        return t.kind == .keyword && t.word == w
    }

    func isSym(_ s: String) -> Bool {
        let t = peek
        return t.kind == .sym && t.text == s
    }

    mutating func acceptKw(_ w: String) -> Bool {
        if isKw(w) {
            advance()
            return true
        }
        return false
    }

    mutating func acceptSym(_ s: String) -> Bool {
        if isSym(s) {
            advance()
            return true
        }
        return false
    }

    mutating func expectKw(_ w: String) {
        if !acceptKw(w) {
            fail()
        }
    }

    mutating func expectSym(_ s: String) {
        if !acceptSym(s) {
            fail()
        }
    }

    mutating func expectIdent() -> String {
        let t = peek
        if t.kind == .ident {
            advance()
            return t.text
        }
        fail()
        return ""
    }

    mutating func expectInt() -> Int {
        let t = peek
        if t.kind == .num {
            advance()
            return t.num
        }
        fail()
        return 0
    }

    // ---- expressions ----

    // expr := and {OR and}
    mutating func expr() -> Node {
        var left = and()
        while acceptKw("OR") {
            let right = and()
            left = Node(e: .binary(.or, left, right), start: left.start, end: right.end)
        }
        return left
    }

    // and := not {AND not}
    mutating func and() -> Node {
        var left = not()
        while acceptKw("AND") {
            let right = not()
            left = Node(e: .binary(.and, left, right), start: left.start, end: right.end)
        }
        return left
    }

    // not := NOT not | cmp
    mutating func not() -> Node {
        let start = peek.pos
        if acceptKw("NOT") {
            let inner = not()
            return Node(e: .unary(.not, inner), start: start, end: inner.end)
        }
        return cmp()
    }

    // the comparison operator at the current token, or nil
    func cmpOp() -> Op? {
        let t = peek
        if t.kind == .keyword {
            if t.word == "CONTAINS" { return .contains }
            if t.word == "STARTS" { return .starts }
            return nil
        }
        if t.kind != .sym {
            return nil
        }
        switch t.text {
        case "=": return .eq
        case "!=": return .ne
        case "<": return .lt
        case "<=": return .le
        case ">": return .gt
        case ">=": return .ge
        default: return nil
        }
    }

    // cmp := sum [op sum]
    mutating func cmp() -> Node {
        let left = sum()
        guard let op = cmpOp() else {
            return left
        }
        advance()
        let right = sum()
        return Node(e: .binary(op, left, right), start: left.start, end: right.end)
    }

    // sum := prod {(+|-) prod}
    mutating func sum() -> Node {
        var left = prod()
        while true {
            let op: Op
            if isSym("+") {
                op = .add
            } else if isSym("-") {
                op = .sub
            } else {
                break
            }
            advance()
            let right = prod()
            left = Node(e: .binary(op, left, right), start: left.start, end: right.end)
        }
        return left
    }

    // prod := unary {(*|/|%) unary}
    mutating func prod() -> Node {
        var left = unary()
        while true {
            let op: Op
            if isSym("*") {
                op = .mul
            } else if isSym("/") {
                op = .div
            } else if isSym("%") {
                op = .mod
            } else {
                break
            }
            advance()
            let right = unary()
            left = Node(e: .binary(op, left, right), start: left.start, end: right.end)
        }
        return left
    }

    // unary := - unary | atom
    mutating func unary() -> Node {
        let start = peek.pos
        if acceptSym("-") {
            let inner = unary()
            return Node(e: .unary(.neg, inner), start: start, end: inner.end)
        }
        return atom()
    }

    // colref := ident [. ident]
    mutating func colref() -> Node {
        let start = peek.pos
        let first = expectIdent()
        if acceptSym(".") {
            let second = expectIdent()
            return Node(e: .col(first, second), start: start, end: lastEnd)
        }
        return Node(e: .col("", first), start: start, end: lastEnd)
    }

    // atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
    mutating func atom() -> Node {
        let t = peek
        if t.kind == .num {
            advance()
            return Node(e: .num(t.num), start: t.pos, end: t.end)
        }
        if t.kind == .str {
            advance()
            return Node(e: .str(t.word), start: t.pos, end: t.end)
        }
        if t.kind == .ident {
            return colref()
        }
        if t.kind == .keyword, let f = aggFunc(t.word) {
            advance()
            expectSym("(")
            if f == .count && acceptSym("*") {
                expectSym(")")
                return Node(e: .countStar, start: t.pos, end: lastEnd)
            }
            let arg = expr()
            expectSym(")")
            return Node(e: .agg(f, arg), start: t.pos, end: lastEnd)
        }
        if acceptSym("(") {
            let inner = expr()
            expectSym(")")
            return Node(e: inner.e, start: t.pos, end: lastEnd)
        }
        fail()
        return .empty
    }

    // ---- statements ----

    mutating func item() -> Item {
        let start = peek.pos
        let e = expr()
        let text = slice(src, start, Swift.max(start, lastEnd))
        var alias = ""
        if acceptKw("AS") {
            alias = expectIdent()
        }
        return Item(expr: e, alias: alias, text: text)
    }

    // oitem := (ident | ident.ident | int) [ASC | DESC]
    mutating func orderItem() -> OrderItem {
        var o = OrderItem()
        if peek.kind == .num {
            o.position = expectInt()
        } else {
            o.name = expectIdent()
            if acceptSym(".") {
                o.name += "." + expectIdent()
            }
        }
        if acceptKw("DESC") {
            o.desc = true
        } else {
            _ = acceptKw("ASC")
        }
        return o
    }

    mutating func select() -> Select {
        var s = Select()
        expectKw("SELECT")
        if acceptSym("*") {
            s.star = true
        } else {
            s.items.append(item())
            while acceptSym(",") {
                s.items.append(item())
            }
        }
        expectKw("FROM")
        s.table = expectIdent()
        while acceptKw("JOIN") {
            let name = expectIdent()
            expectKw("ON")
            let left = colref()
            expectSym("=")
            let right = colref()
            let cond = Node(e: .binary(.eq, left, right), start: left.start, end: right.end)
            s.joins.append(Join(table: name, cond: cond))
        }
        if acceptKw("WHERE") {
            s.hasWhere = true
            s.cond = expr()
        }
        if acceptKw("GROUP") {
            expectKw("BY")
            s.group.append(colref())
            while acceptSym(",") {
                s.group.append(colref())
            }
        }
        if acceptKw("ORDER") {
            expectKw("BY")
            s.order.append(orderItem())
            while acceptSym(",") {
                s.order.append(orderItem())
            }
        }
        if acceptKw("LIMIT") {
            s.hasLimit = true
            s.limit = expectInt()
        }
        return s
    }

    // literal := int | -int | 'text'
    mutating func literal() -> Node {
        let t = peek
        if t.kind == .str {
            advance()
            return Node(e: .str(t.word), start: t.pos, end: t.end)
        }
        let neg = acceptSym("-")
        let v = expectInt()
        return Node(e: .num(neg ? -v : v), start: t.pos, end: lastEnd)
    }

    mutating func insert() -> Insert {
        expectKw("INSERT")
        expectKw("INTO")
        let name = expectIdent()
        expectKw("VALUES")
        expectSym("(")
        var values = [literal()]
        while acceptSym(",") {
            values.append(literal())
        }
        expectSym(")")
        return Insert(table: name, values: values)
    }

    mutating func assign() -> Assign {
        let col = expectIdent()
        expectSym("=")
        return Assign(col: col, expr: expr())
    }

    mutating func update() -> Update {
        expectKw("UPDATE")
        let name = expectIdent()
        expectKw("SET")
        var sets = [assign()]
        while acceptSym(",") {
            sets.append(assign())
        }
        var u = Update(table: name, sets: sets)
        if acceptKw("WHERE") {
            u.hasWhere = true
            u.cond = expr()
        }
        return u
    }

    mutating func delete() -> Delete {
        expectKw("DELETE")
        expectKw("FROM")
        var d = Delete(table: expectIdent())
        if acceptKw("WHERE") {
            d.hasWhere = true
            d.cond = expr()
        }
        return d
    }

    mutating func createIndex() -> CreateIndex {
        expectKw("CREATE")
        expectKw("INDEX")
        expectKw("ON")
        let name = expectIdent()
        expectSym("(")
        let col = expectIdent()
        expectSym(")")
        return CreateIndex(table: name, col: col)
    }
}

// Parses one statement. An optional ";" may end it; nothing may follow.
func parse(_ src: String) -> Parsed {
    var p = Parser(src)
    var stmt = Stmt.none
    if p.isKw("SELECT") {
        stmt = .select(p.select())
    } else if p.acceptKw("EXPLAIN") {
        stmt = .explain(p.select())
    } else if p.isKw("INSERT") {
        stmt = .insert(p.insert())
    } else if p.isKw("UPDATE") {
        stmt = .update(p.update())
    } else if p.isKw("DELETE") {
        stmt = .delete(p.delete())
    } else if p.isKw("CREATE") {
        stmt = .index(p.createIndex())
    } else {
        p.fail()
    }
    _ = p.acceptSym(";")
    if p.peek.kind != .end {
        p.fail()
    }
    return Parsed(stmt: stmt, err: p.err)
}
