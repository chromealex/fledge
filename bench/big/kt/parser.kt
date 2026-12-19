// Recursive descent parser: statement text to syntax tree.
// After the first error the parser sees only the end token, so every loop stops quickly.

class Parsed(val stmt: Stmt, val err: String) // err is "" when the statement is valid

private class Parser(private val src: String) {
    private val toks = tokenize(src)
    private var pos = 0
    var err = ""

    fun peek(): Token = if (err.isEmpty()) toks[pos] else toks.last()

    // records "unexpected TOKEN at N" for the current token, unless there is an error already
    fun fail() {
        if (err.isEmpty()) {
            val t = toks[pos]
            err = "unexpected ${t.text} at ${t.pos}"
        }
    }

    fun advance() {
        if (err.isEmpty() && peek().kind != Tok.END) {
            pos++
        }
    }

    // end of the last token taken
    private fun lastEnd() = if (pos == 0) 0 else toks[pos - 1].end

    fun isKw(w: String): Boolean {
        val t = peek()
        return t.kind == Tok.KEYWORD && t.word == w
    }

    private fun isSym(s: String): Boolean {
        val t = peek()
        return t.kind == Tok.SYM && t.text == s
    }

    fun acceptKw(w: String): Boolean {
        if (isKw(w)) {
            advance()
            return true
        }
        return false
    }

    fun acceptSym(s: String): Boolean {
        if (isSym(s)) {
            advance()
            return true
        }
        return false
    }

    private fun expectKw(w: String) {
        if (!acceptKw(w)) {
            fail()
        }
    }

    private fun expectSym(s: String) {
        if (!acceptSym(s)) {
            fail()
        }
    }

    private fun expectIdent(): String {
        val t = peek()
        if (t.kind == Tok.IDENT) {
            advance()
            return t.text
        }
        fail()
        return ""
    }

    private fun expectInt(): Long {
        val t = peek()
        if (t.kind == Tok.NUM) {
            advance()
            return t.num
        }
        fail()
        return 0
    }

    // ---- expressions ----

    // expr := and {OR and}
    private fun expr(): Node {
        var left = and()
        while (acceptKw("OR")) {
            val right = and()
            left = Node(Expr.Binary(OP_OR, left, right), left.start, right.end)
        }
        return left
    }

    // and := not {AND not}
    private fun and(): Node {
        var left = not()
        while (acceptKw("AND")) {
            val right = not()
            left = Node(Expr.Binary(OP_AND, left, right), left.start, right.end)
        }
        return left
    }

    // not := NOT not | cmp
    private fun not(): Node {
        val start = peek().pos
        if (acceptKw("NOT")) {
            val inner = not()
            return Node(Expr.Unary(OP_NOT, inner), start, inner.end)
        }
        return cmp()
    }

    // the comparison operator at the current token, or 0
    private fun cmpOp(): Int {
        val t = peek()
        if (t.kind == Tok.KEYWORD) {
            return when (t.word) {
                "CONTAINS" -> OP_CONTAINS
                "STARTS" -> OP_STARTS
                else -> 0
            }
        }
        if (t.kind != Tok.SYM) {
            return 0
        }
        return when (t.text) {
            "=" -> OP_EQ
            "!=" -> OP_NE
            "<" -> OP_LT
            "<=" -> OP_LE
            ">" -> OP_GT
            ">=" -> OP_GE
            else -> 0
        }
    }

    // cmp := sum [op sum]
    private fun cmp(): Node {
        val left = sum()
        val op = cmpOp()
        if (op == 0) {
            return left
        }
        advance()
        val right = sum()
        return Node(Expr.Binary(op, left, right), left.start, right.end)
    }

    // sum := prod {(+|-) prod}
    private fun sum(): Node {
        var left = prod()
        while (true) {
            val op = when {
                isSym("+") -> OP_ADD
                isSym("-") -> OP_SUB
                else -> break
            }
            advance()
            val right = prod()
            left = Node(Expr.Binary(op, left, right), left.start, right.end)
        }
        return left
    }

    // prod := unary {(*|/|%) unary}
    private fun prod(): Node {
        var left = unary()
        while (true) {
            val op = when {
                isSym("*") -> OP_MUL
                isSym("/") -> OP_DIV
                isSym("%") -> OP_MOD
                else -> break
            }
            advance()
            val right = unary()
            left = Node(Expr.Binary(op, left, right), left.start, right.end)
        }
        return left
    }

    // unary := - unary | atom
    private fun unary(): Node {
        val start = peek().pos
        if (acceptSym("-")) {
            val inner = unary()
            return Node(Expr.Unary(OP_NEG, inner), start, inner.end)
        }
        return atom()
    }

    // colref := ident [. ident]
    private fun colref(): Node {
        val start = peek().pos
        val first = expectIdent()
        if (acceptSym(".")) {
            val second = expectIdent()
            return Node(Expr.Col(first, second), start, lastEnd())
        }
        return Node(Expr.Col("", first), start, lastEnd())
    }

    // atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
    private fun atom(): Node {
        val t = peek()
        if (t.kind == Tok.NUM) {
            advance()
            return Node(Expr.Num(t.num), t.pos, t.end)
        }
        if (t.kind == Tok.STR) {
            advance()
            return Node(Expr.Str(t.word), t.pos, t.end)
        }
        if (t.kind == Tok.IDENT) {
            return colref()
        }
        if (t.kind == Tok.KEYWORD && aggFunc(t.word) != 0) {
            val f = aggFunc(t.word)
            advance()
            expectSym("(")
            if (f == AGG_COUNT && acceptSym("*")) {
                expectSym(")")
                return Node(Expr.CountStar, t.pos, lastEnd())
            }
            val arg = expr()
            expectSym(")")
            return Node(Expr.Agg(f, arg), t.pos, lastEnd())
        }
        if (acceptSym("(")) {
            val inner = expr()
            expectSym(")")
            return Node(inner.e, t.pos, lastEnd())
        }
        fail()
        return emptyNode()
    }

    // ---- statements ----

    private fun item(): Item {
        val start = peek().pos
        val e = expr()
        val text = src.substring(start, maxOf(start, lastEnd()))
        var alias = ""
        if (acceptKw("AS")) {
            alias = expectIdent()
        }
        return Item(e, alias, text)
    }

    // oitem := (ident | ident.ident | int) [ASC | DESC]
    private fun orderItem(): OrderItem {
        val o = OrderItem()
        if (peek().kind == Tok.NUM) {
            o.position = expectInt()
        } else {
            o.name = expectIdent()
            if (acceptSym(".")) {
                o.name = o.name + "." + expectIdent()
            }
        }
        if (acceptKw("DESC")) {
            o.desc = true
        } else {
            acceptKw("ASC")
        }
        return o
    }

    fun select(): Select {
        val s = Select()
        expectKw("SELECT")
        if (acceptSym("*")) {
            s.star = true
        } else {
            s.items.add(item())
            while (acceptSym(",")) {
                s.items.add(item())
            }
        }
        expectKw("FROM")
        s.table = expectIdent()
        while (acceptKw("JOIN")) {
            val name = expectIdent()
            expectKw("ON")
            val left = colref()
            expectSym("=")
            val right = colref()
            val cond = Node(Expr.Binary(OP_EQ, left, right), left.start, right.end)
            s.joins.add(Join(name, cond))
        }
        if (acceptKw("WHERE")) {
            s.hasWhere = true
            s.cond = expr()
        }
        if (acceptKw("GROUP")) {
            expectKw("BY")
            s.group.add(colref())
            while (acceptSym(",")) {
                s.group.add(colref())
            }
        }
        if (acceptKw("ORDER")) {
            expectKw("BY")
            s.order.add(orderItem())
            while (acceptSym(",")) {
                s.order.add(orderItem())
            }
        }
        if (acceptKw("LIMIT")) {
            s.hasLimit = true
            s.limit = expectInt()
        }
        return s
    }

    // literal := int | -int | 'text'
    private fun literal(): Node {
        val t = peek()
        if (t.kind == Tok.STR) {
            advance()
            return Node(Expr.Str(t.word), t.pos, t.end)
        }
        val neg = acceptSym("-")
        val v = expectInt()
        return Node(Expr.Num(if (neg) -v else v), t.pos, lastEnd())
    }

    fun insert(): Insert {
        expectKw("INSERT")
        expectKw("INTO")
        val name = expectIdent()
        expectKw("VALUES")
        expectSym("(")
        val values = mutableListOf(literal())
        while (acceptSym(",")) {
            values.add(literal())
        }
        expectSym(")")
        return Insert(name, values)
    }

    private fun assign(): Assign {
        val col = expectIdent()
        expectSym("=")
        return Assign(col, expr())
    }

    fun update(): Update {
        expectKw("UPDATE")
        val u = Update(expectIdent())
        expectKw("SET")
        u.sets.add(assign())
        while (acceptSym(",")) {
            u.sets.add(assign())
        }
        if (acceptKw("WHERE")) {
            u.hasWhere = true
            u.cond = expr()
        }
        return u
    }

    fun delete(): Delete {
        expectKw("DELETE")
        expectKw("FROM")
        val d = Delete(expectIdent())
        if (acceptKw("WHERE")) {
            d.hasWhere = true
            d.cond = expr()
        }
        return d
    }

    fun createIndex(): CreateIndex {
        expectKw("CREATE")
        expectKw("INDEX")
        expectKw("ON")
        val name = expectIdent()
        expectSym("(")
        val col = expectIdent()
        expectSym(")")
        return CreateIndex(name, col)
    }
}

private fun aggFunc(w: String) = when (w) {
    "COUNT" -> AGG_COUNT
    "SUM" -> AGG_SUM
    "MIN" -> AGG_MIN
    "MAX" -> AGG_MAX
    "AVG" -> AGG_AVG
    else -> 0
}

// Parses one statement. An optional ";" may end it; nothing may follow.
fun parse(src: String): Parsed {
    val p = Parser(src)
    var stmt: Stmt = Stmt.NoStmt
    if (p.isKw("SELECT")) {
        stmt = Stmt.SelectStmt(p.select())
    } else if (p.acceptKw("EXPLAIN")) {
        stmt = Stmt.ExplainStmt(p.select())
    } else if (p.isKw("INSERT")) {
        stmt = Stmt.InsertStmt(p.insert())
    } else if (p.isKw("UPDATE")) {
        stmt = Stmt.UpdateStmt(p.update())
    } else if (p.isKw("DELETE")) {
        stmt = Stmt.DeleteStmt(p.delete())
    } else if (p.isKw("CREATE")) {
        stmt = Stmt.IndexStmt(p.createIndex())
    } else {
        p.fail()
    }
    p.acceptSym(";")
    if (p.peek().kind != Tok.END) {
        p.fail()
    }
    return Parsed(stmt, p.err)
}
