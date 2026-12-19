// Binds names of a statement to tables and columns, checks types and picks the access path.

// An expression with columns resolved and types checked.
sealed interface Code {
    class IntLit(val value: Long) : Code
    class TextLit(val text: String) : Code
    class IntCol(val slot: Int, val col: Int) : Code // slot of the table in the query, column
    class TextCol(val slot: Int, val col: Int) : Code
    class AggVal(val index: Int) : Code // value of the aggregate with this number in the current group
    class Neg(val a: Code) : Code
    class Not(val a: Code) : Code
    class And(val a: Code, val b: Code) : Code
    class Or(val a: Code, val b: Code) : Code
    class Arith(val op: Int, val a: Code, val b: Code) : Code   // OP_ADD .. OP_MOD
    class CmpInt(val op: Int, val a: Code, val b: Code) : Code  // OP_EQ .. OP_GE
    class CmpText(val op: Int, val a: Code, val b: Code) : Code
    class Contains(val a: Code, val b: Code) : Code
    class Starts(val a: Code, val b: Code) : Code
}

class Bound(val code: Code, val isText: Boolean)

class AggSpec(val func: Int, val arg: Code) // arg is not used by COUNT

// where the rows of the first table come from
class Access(val useIndex: Boolean, val index: Int, val col: Int, val isText: Boolean, val keyInt: Long, val keyText: String)

class JoinPlan(
    val slot: Int,      // slot of the joined table
    val col: Int,       // its ON column
    val otherSlot: Int, // the earlier table of the ON condition
    val otherCol: Int,
    val isText: Boolean,
    val index: Int,     // index of the joined table on col, or -1 for a temporary hash table
)

class OutCol(val name: String, val code: Code, val isText: Boolean)

class SortKey(val col: Int, val desc: Boolean) // col: output column

class Query {
    var err = ""
    val tables = mutableListOf<Int>() // positions in the database: FROM table, then the joined ones (the slots)
    val names = mutableListOf<String>()
    var access = Access(false, 0, 0, false, 0, "")
    val joins = mutableListOf<JoinPlan>()
    var hasFilter = false
    var filter: Code = Code.IntLit(1)
    val group = mutableListOf<Code>()
    val groupText = mutableListOf<Boolean>()
    var grouped = false // GROUP BY or aggregates: output rows are groups
    var aggs = mutableListOf<AggSpec>()
    val outs = mutableListOf<OutCol>()     // output columns; for UPDATE the new values
    val setCols = mutableListOf<Int>()     // UPDATE: the column each of outs goes to
    val keys = mutableListOf<SortKey>()
    var hasLimit = false
    var limit = 0L
}

private class ColPos(val slot: Int, val col: Int, val isText: Boolean) {
    fun code(): Code = if (isText) Code.TextCol(slot, col) else Code.IntCol(slot, col)
}

private fun bad() = Bound(Code.IntLit(0), false)

private class Binder(private val src: String, private val db: Db, q: Query) {
    private val tables = q.tables.toList()
    private val names = q.names.toList()
    var visible = q.tables.size // only the first slots can be named (ON conditions)
    var aggsOk = false
    private var inAgg = false
    var aggs = mutableListOf<AggSpec>()
    var err = ""

    fun table(slot: Int) = db.tables[tables[slot]]

    fun fail(msg: String) {
        if (err.isEmpty()) {
            err = msg
        }
    }

    fun textOf(n: Node) = src.substring(n.start, n.end)

    fun mismatch(n: Node) = fail("type mismatch in ${textOf(n)}")

    private fun colName(qual: String, col: String) = if (qual.isEmpty()) col else "$qual.$col"

    // Finds a column: table.col, or col alone if exactly one visible table has it; null if there is none.
    fun resolve(qual: String, col: String): ColPos? {
        if (qual.isNotEmpty()) {
            for (s in 0 until visible) {
                if (names[s] == qual) {
                    val t = table(s)
                    val ci = colIndex(t, col)
                    if (ci < 0) {
                        break
                    }
                    return ColPos(s, ci, t.cols[ci].isText)
                }
            }
            fail("unknown column ${colName(qual, col)}")
            return null
        }
        var foundSlot = -1
        var foundCol = -1
        var count = 0
        for (s in 0 until visible) {
            val ci = colIndex(table(s), col)
            if (ci >= 0) {
                count++
                if (foundSlot < 0) {
                    foundSlot = s
                    foundCol = ci
                }
            }
        }
        if (count == 0) {
            fail("unknown column $col")
            return null
        }
        if (count > 1) {
            fail("ambiguous column $col")
            return null
        }
        return ColPos(foundSlot, foundCol, table(foundSlot).cols[foundCol].isText)
    }

    private fun aggregate(n: Node, func: Int, arg: Node?): Bound {
        if (!aggsOk || inAgg) {
            fail("aggregate not allowed here")
            return bad()
        }
        var code: Code = Code.IntLit(0)
        if (arg != null) {
            inAgg = true
            val x = bind(arg)
            inAgg = false
            if (err.isNotEmpty()) {
                return bad()
            }
            if (x.isText && func != AGG_COUNT) {
                mismatch(n)
                return bad()
            }
            code = x.code
        }
        aggs.add(AggSpec(func, code))
        return Bound(Code.AggVal(aggs.size - 1), false)
    }

    private fun binary(n: Node, op: Int, l: Bound, r: Bound): Bound {
        val lc = l.code
        val rc = r.code
        if (op == OP_CONTAINS || op == OP_STARTS) {
            if (!l.isText || !r.isText) {
                mismatch(n)
                return bad()
            }
            if (op == OP_CONTAINS) {
                return Bound(Code.Contains(lc, rc), false)
            }
            return Bound(Code.Starts(lc, rc), false)
        }
        if (op in OP_EQ..OP_GE) {
            if (l.isText != r.isText) {
                mismatch(n)
                return bad()
            }
            if (l.isText) {
                return Bound(Code.CmpText(op, lc, rc), false)
            }
            return Bound(Code.CmpInt(op, lc, rc), false)
        }
        // arithmetic, AND, OR: integers only
        if (l.isText || r.isText) {
            mismatch(n)
            return bad()
        }
        if (op == OP_AND) {
            return Bound(Code.And(lc, rc), false)
        }
        if (op == OP_OR) {
            return Bound(Code.Or(lc, rc), false)
        }
        return Bound(Code.Arith(op, lc, rc), false)
    }

    // Binds an expression; on an error err is set and the result is a placeholder.
    fun bind(n: Node): Bound {
        if (err.isNotEmpty()) {
            return bad()
        }
        return when (val e = n.e) {
            is Expr.Num -> Bound(Code.IntLit(e.value), false)
            is Expr.Str -> Bound(Code.TextLit(e.text), true)
            is Expr.Col -> resolve(e.table, e.name)?.let { Bound(it.code(), it.isText) } ?: bad()
            is Expr.Unary -> {
                val x = bind(e.a)
                when {
                    err.isNotEmpty() -> bad()
                    x.isText -> {
                        mismatch(n)
                        bad()
                    }
                    e.op == OP_NEG -> Bound(Code.Neg(x.code), false)
                    else -> Bound(Code.Not(x.code), false)
                }
            }
            is Expr.Binary -> {
                val l = bind(e.a)
                val r = bind(e.b)
                if (err.isNotEmpty()) bad() else binary(n, e.op, l, r)
            }
            is Expr.Agg -> aggregate(n, e.func, e.arg)
            Expr.CountStar -> aggregate(n, AGG_COUNT, null)
        }
    }

    // Binds a WHERE condition, which must be an integer.
    fun bindCond(n: Node): Code {
        aggsOk = false
        val x = bind(n)
        if (err.isEmpty() && x.isText) {
            mismatch(n)
        }
        return x.code
    }
}

private fun addTable(q: Query, db: Db, name: String): Boolean {
    val at = findTable(db, name)
    if (at < 0) {
        q.err = "unknown table $name"
        return false
    }
    q.tables.add(at)
    q.names.add(name)
    return true
}

// ---- access path ----

// the conjuncts of a chain of AND, in source order
private fun conjuncts(n: Node, out: MutableList<Node>) {
    val e = n.e
    if (e is Expr.Binary && e.op == OP_AND) {
        conjuncts(e.a, out)
        conjuncts(e.b, out)
        return
    }
    out.add(n)
}

// Uses an index for "col = literal" when col is an indexed column of the first table.
private fun tryIndex(b: Binder, q: Query, col: Node, lit: Node): Boolean {
    val c = col.e as? Expr.Col ?: return false
    var keyInt = 0L
    var keyText = ""
    when (val l = lit.e) {
        is Expr.Num -> keyInt = l.value
        is Expr.Str -> keyText = l.text
        else -> return false
    }
    val p = b.resolve(c.table, c.name)
    if (p == null || p.slot != 0) {
        return false
    }
    val at = findIndex(b.table(0), p.col)
    if (at < 0) {
        return false
    }
    q.access = Access(true, at, p.col, p.isText, keyInt, keyText)
    return true
}

private fun chooseAccess(b: Binder, q: Query, hasWhere: Boolean, cond: Node) {
    if (!hasWhere) {
        return
    }
    val parts = mutableListOf<Node>()
    conjuncts(cond, parts)
    for (n in parts) {
        val e = n.e
        if (e is Expr.Binary && e.op == OP_EQ && (tryIndex(b, q, e.a, e.b) || tryIndex(b, q, e.b, e.a))) {
            return
        }
    }
}

// ---- statements ----

private fun planJoin(b: Binder, q: Query, k: Int, j: Join) {
    val slot = k + 1
    b.visible = slot + 1
    b.aggsOk = false
    var lq = ""
    var lc = ""
    var rq = ""
    var rc = ""
    var rightText = ""
    val cond = j.cond.e
    if (cond is Expr.Binary) {
        val l = cond.a.e
        if (l is Expr.Col) {
            lq = l.table
            lc = l.name
        }
        val r = cond.b.e
        if (r is Expr.Col) {
            rq = r.table
            rc = r.name
        }
        rightText = b.textOf(cond.b)
    }
    val lp = b.resolve(lq, lc) ?: return
    val rp = b.resolve(rq, rc) ?: return
    var mine = lp
    var other = rp
    if (rp.slot == slot && lp.slot < slot) {
        mine = rp
        other = lp
    } else if (!(lp.slot == slot && rp.slot < slot)) {
        b.fail("unknown column $rightText")
        return
    }
    if (mine.isText != other.isText) {
        b.mismatch(j.cond)
        return
    }
    val index = findIndex(b.table(slot), mine.col)
    q.joins.add(JoinPlan(slot, mine.col, other.slot, other.col, mine.isText, index))
}

private fun planOrder(q: Query, s: Select) {
    for (o in s.order) {
        val col = if (o.name.isEmpty()) {
            if (o.position >= 1 && o.position <= q.outs.size) o.position.toInt() - 1 else -1
        } else {
            q.outs.indexOfFirst { it.name == o.name }
        }
        if (col < 0) {
            q.err = if (o.name.isEmpty()) "unknown column ${o.position}" else "unknown column ${o.name}"
            return
        }
        q.keys.add(SortKey(col, o.desc))
    }
}

// Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
fun planSelect(db: Db, s: Select, src: String): Query {
    val q = Query()
    if (!addTable(q, db, s.table)) {
        return q
    }
    for (j in s.joins) {
        if (!addTable(q, db, j.table)) {
            return q
        }
    }
    val b = Binder(src, db, q)
    if (s.star) {
        for (slot in q.tables.indices) {
            val t = db.tables[q.tables[slot]]
            for ((ci, c) in t.cols.withIndex()) {
                val p = ColPos(slot, ci, c.isText)
                q.outs.add(OutCol("${t.name}.${c.name}", p.code(), p.isText))
            }
        }
    } else {
        for (it in s.items) {
            b.aggsOk = true
            val x = b.bind(it.expr)
            val name = if (it.alias.isEmpty()) it.text else it.alias
            q.outs.add(OutCol(name, x.code, x.isText))
        }
    }
    for ((k, j) in s.joins.withIndex()) {
        if (b.err.isEmpty()) {
            planJoin(b, q, k, j)
        }
    }
    b.visible = q.tables.size
    if (s.hasWhere) {
        q.hasFilter = true
        q.filter = b.bindCond(s.cond)
    }
    for (g in s.group) {
        b.aggsOk = false
        val x = b.bind(g)
        q.group.add(x.code)
        q.groupText.add(x.isText)
    }
    if (b.err.isNotEmpty()) {
        q.err = b.err
        return q
    }
    q.aggs = b.aggs
    b.aggs = mutableListOf()
    q.grouped = q.group.isNotEmpty() || q.aggs.isNotEmpty()
    planOrder(q, s)
    if (q.err.isNotEmpty()) {
        return q
    }
    q.hasLimit = s.hasLimit
    q.limit = s.limit
    chooseAccess(b, q, s.hasWhere, s.cond)
    return q
}

// Plans UPDATE: outs[i] is the new value of column setCols[i].
fun planUpdate(db: Db, u: Update, src: String): Query {
    val q = Query()
    if (!addTable(q, db, u.table)) {
        return q
    }
    val b = Binder(src, db, q)
    val t = db.tables[q.tables[0]]
    for (a in u.sets) {
        val ci = colIndex(t, a.col)
        if (ci < 0) {
            b.fail("unknown column ${a.col}")
            break
        }
        b.aggsOk = false
        val x = b.bind(a.expr)
        if (b.err.isEmpty() && x.isText != t.cols[ci].isText) {
            b.mismatch(a.expr)
        }
        q.outs.add(OutCol(a.col, x.code, x.isText))
        q.setCols.add(ci)
    }
    if (u.hasWhere) {
        q.hasFilter = true
        q.filter = b.bindCond(u.cond)
    }
    if (b.err.isNotEmpty()) {
        q.err = b.err
        return q
    }
    chooseAccess(b, q, u.hasWhere, u.cond)
    return q
}

fun planDelete(db: Db, d: Delete, src: String): Query {
    val q = Query()
    if (!addTable(q, db, d.table)) {
        return q
    }
    val b = Binder(src, db, q)
    if (d.hasWhere) {
        q.hasFilter = true
        q.filter = b.bindCond(d.cond)
    }
    if (b.err.isNotEmpty()) {
        q.err = b.err
        return q
    }
    chooseAccess(b, q, d.hasWhere, d.cond)
    return q
}

// The lines EXPLAIN prints.
fun explain(db: Db, q: Query): MutableList<String> {
    val lines = mutableListOf<String>()
    val t = db.tables[q.tables[0]]
    if (q.access.useIndex) {
        val value = if (q.access.isText) "'${q.access.keyText}'" else q.access.keyInt.toString()
        lines.add("index ${t.name}.${t.cols[q.access.col].name} = $value")
    } else {
        lines.add("scan ${t.name}")
    }
    for (j in q.joins) {
        val jt = db.tables[q.tables[j.slot]]
        val how = if (j.index >= 0) "index" else "hash"
        lines.add("join ${jt.name} by $how ${jt.name}.${jt.cols[j.col].name}")
    }
    if (q.hasFilter) {
        lines.add("filter")
    }
    if (q.group.isNotEmpty()) {
        lines.add("group by ${q.group.size} columns")
    } else if (q.aggs.isNotEmpty()) {
        lines.add("aggregate")
    }
    if (q.keys.isNotEmpty()) {
        lines.add("sort by ${q.keys.size} keys")
    }
    if (q.hasLimit) {
        lines.add("limit ${q.limit}")
    }
    return lines
}
