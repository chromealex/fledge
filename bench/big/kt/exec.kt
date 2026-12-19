// Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.

// The result of one statement.
class Result {
    var err = ""          // "" when the statement worked
    var isTable = false   // SELECT: names, columns and order are set; else lines
    var lines = mutableListOf<String>()
    val names = mutableListOf<String>()
    val isText = mutableListOf<Boolean>()
    val ints = mutableListOf<MutableList<Long>>()     // per output column, used for integer columns
    val texts = mutableListOf<MutableList<String>>()  // per output column, used for text columns
    var order = mutableListOf<Int>()                  // the rows of the result, after ORDER BY and LIMIT

    val rowCount get() = order.size
}

// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
private class Ctx(val tables: Array<Table>, val rows: List<Int>) {
    var base: Int? = 0 // where the current combination starts in rows (combinations, one row number per table)
    var aggs = LongArray(0)
    var aggBase = 0
}

private fun errorResult(msg: String) = Result().apply { err = msg }

private fun message(line: String) = Result().apply { lines.add(line) }

// ---- expressions ----

private fun flag(b: Boolean): Long = if (b) 1 else 0

private fun arith(op: Int, a: Long, b: Long): Long = when (op) {
    OP_ADD -> a + b
    OP_SUB -> a - b
    OP_MUL -> a * b
    OP_DIV -> if (b == 0L) 0 else a / b
    else -> if (b == 0L) 0 else a % b
}

private fun testCmp(op: Int, c: Int): Long = when (op) {
    OP_EQ -> flag(c == 0)
    OP_NE -> flag(c != 0)
    OP_LT -> flag(c < 0)
    OP_LE -> flag(c <= 0)
    OP_GT -> flag(c > 0)
    else -> flag(c >= 0)
}

private fun evalInt(c: Code, x: Ctx): Long = when (c) {
    is Code.IntLit -> c.value
    is Code.IntCol -> x.base?.let { x.tables[c.slot].cols[c.col].ints[x.rows[it + c.slot]] } ?: 0
    is Code.AggVal -> x.aggs[x.aggBase + c.index]
    is Code.Neg -> -evalInt(c.a, x)
    is Code.Not -> flag(evalInt(c.a, x) == 0L)
    is Code.And -> flag(evalInt(c.a, x) != 0L && evalInt(c.b, x) != 0L)
    is Code.Or -> flag(evalInt(c.a, x) != 0L || evalInt(c.b, x) != 0L)
    is Code.Arith -> arith(c.op, evalInt(c.a, x), evalInt(c.b, x))
    is Code.CmpInt -> testCmp(c.op, evalInt(c.a, x).compareTo(evalInt(c.b, x)))
    is Code.CmpText -> testCmp(c.op, evalText(c.a, x).compareTo(evalText(c.b, x)))
    is Code.Contains -> flag(evalText(c.b, x) in evalText(c.a, x))
    is Code.Starts -> flag(evalText(c.a, x).startsWith(evalText(c.b, x)))
    else -> 0
}

private fun evalText(c: Code, x: Ctx): String = when (c) {
    is Code.TextLit -> c.text
    is Code.TextCol -> x.base?.let { x.tables[c.slot].cols[c.col].texts[x.rows[it + c.slot]] } ?: ""
    else -> ""
}

// ---- rows ----

// rows of the first table: the rows of the chosen index key, or all live rows
private fun candidates(db: Db, q: Query): MutableList<Int> {
    val t = db.tables[q.tables[0]]
    if (!q.access.useIndex) {
        return liveRows(t)
    }
    val ix = t.indexes[q.access.index]
    if (q.access.isText) {
        return rowsOfText(ix, q.access.keyText).toMutableList()
    }
    return rowsOfInt(ix, q.access.keyInt).toMutableList()
}

private fun newCtx(db: Db, q: Query, rows: List<Int>) = Ctx(Array(q.tables.size) { db.tables[q.tables[it]] }, rows)

// Extends every combination of width w by the matching rows of the joined table.
private fun join(db: Db, q: Query, rows: List<Int>, w: Int, j: JoinPlan): MutableList<Int> {
    val t = db.tables[q.tables[j.slot]]
    // built even when the table has an index, as the Fledge version does
    val built = buildIndex(t, j.col)
    val ix = if (j.index >= 0) t.indexes[j.index] else built
    val other = db.tables[q.tables[j.otherSlot]].cols[j.otherCol]
    val out = mutableListOf<Int>()
    val n = rows.size / w
    for (c in 0 until n) {
        val base = c * w
        val row = rows[base + j.otherSlot]
        val matches = if (j.isText) rowsOfText(ix, other.texts[row]) else rowsOfInt(ix, other.ints[row])
        for (m in matches) {
            out.addAll(rows.subList(base, base + w))
            out.add(m)
        }
    }
    return out
}

// Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
private fun matchingRows(db: Db, q: Query): List<Int> {
    val rows = candidates(db, q)
    if (!q.hasFilter) {
        return rows
    }
    val x = newCtx(db, q, rows)
    val out = mutableListOf<Int>()
    for ((i, row) in rows.withIndex()) {
        x.base = i
        if (evalInt(q.filter, x) != 0L) {
            out.add(row)
        }
    }
    return out
}

// ---- SELECT ----

private fun addColumns(q: Query, r: Result) {
    r.isTable = true
    for (o in q.outs) {
        r.names.add(o.name)
        r.isText.add(o.isText)
        r.ints.add(mutableListOf())
        r.texts.add(mutableListOf())
    }
}

private fun emitRow(q: Query, r: Result, x: Ctx) {
    for ((i, o) in q.outs.withIndex()) {
        if (o.isText) {
            r.texts[i].add(evalText(o.code, x))
        } else {
            r.ints[i].add(evalInt(o.code, x))
        }
    }
}

// the GROUP BY values of the current combination as one text
private fun groupKey(q: Query, x: Ctx): String {
    val key = StringBuilder()
    for ((i, g) in q.group.withIndex()) {
        if (q.groupText[i]) {
            val s = evalText(g, x)
            key.append(s.length).append(':').append(s).append(';')
        } else {
            key.append(evalInt(g, x)).append(';')
        }
    }
    return key.toString()
}

// Groups the combinations at bases and emits one output row per group; returns the number of groups.
private fun grouped(q: Query, r: Result, x: Ctx, bases: List<Int>): Int {
    val na = q.aggs.size
    val firsts = mutableListOf<Int?>()
    val ids = HashMap<String, Int>()
    val cnt = mutableListOf<Long>()
    val total = mutableListOf<Long>()
    val low = mutableListOf<Long>()
    val high = mutableListOf<Long>()
    fun grow() {
        for (v in listOf(cnt, total, low, high)) {
            repeat(na) { v.add(0) }
        }
    }
    if (q.group.isEmpty()) {
        firsts.add(bases.firstOrNull())
        grow()
    }
    for (b in bases) {
        x.base = b
        var g = 0
        if (q.group.isNotEmpty()) {
            val key = groupKey(q, x)
            val at = ids[key]
            if (at != null) {
                g = at
            } else {
                g = firsts.size
                ids[key] = g
                firsts.add(b)
                grow()
            }
        }
        for ((a, spec) in q.aggs.withIndex()) {
            val at = g * na + a
            cnt[at]++
            if (spec.func != AGG_COUNT) {
                val v = evalInt(spec.arg, x)
                total[at] += v
                if (cnt[at] == 1L || v < low[at]) {
                    low[at] = v
                }
                if (cnt[at] == 1L || v > high[at]) {
                    high[at] = v
                }
            }
        }
    }
    x.aggs = LongArray(cnt.size) { at ->
        when (q.aggs[at % na].func) {
            AGG_COUNT -> cnt[at]
            AGG_SUM -> total[at]
            AGG_MIN -> low[at]
            AGG_MAX -> high[at]
            else -> if (cnt[at] > 0) total[at] / cnt[at] else 0
        }
    }
    for ((g, first) in firsts.withIndex()) {
        x.base = first
        x.aggBase = g * na
        emitRow(q, r, x)
    }
    return firsts.size
}

// the order of output rows a and b by the sort keys (negative when a comes first)
private fun compareRows(r: Result, keys: List<SortKey>, a: Int, b: Int): Int {
    for (k in keys) {
        val c = if (r.isText[k.col]) {
            r.texts[k.col][a].compareTo(r.texts[k.col][b])
        } else {
            r.ints[k.col][a].compareTo(r.ints[k.col][b])
        }
        if (c != 0) {
            return if (k.desc) -c else c
        }
    }
    return 0
}

fun runSelect(db: Db, q: Query): Result {
    val r = Result()
    addColumns(q, r)
    var rows = candidates(db, q)
    var w = 1
    for (j in q.joins) {
        rows = join(db, q, rows, w, j)
        w++
    }
    val x = newCtx(db, q, rows)
    val bases = mutableListOf<Int>()
    for (c in 0 until rows.size / w) {
        x.base = c * w
        if (!q.hasFilter || evalInt(q.filter, x) != 0L) {
            bases.add(c * w)
        }
    }
    val n = if (q.grouped) {
        grouped(q, r, x, bases)
    } else {
        for (b in bases) {
            x.base = b
            emitRow(q, r, x)
        }
        bases.size
    }
    var order = MutableList(n) { it }
    if (q.keys.isNotEmpty()) {
        order.sortWith { a, b -> compareRows(r, q.keys, a, b) } // stable
    }
    if (q.hasLimit && n > q.limit) {
        order = order.subList(0, maxOf(q.limit, 0).toInt()).toMutableList()
    }
    r.order = order
    return r
}

// ---- changes ----

private fun insert(db: Db, ins: Insert, src: String): Result {
    val at = findTable(db, ins.table)
    if (at < 0) {
        return errorResult("unknown table ${ins.table}")
    }
    val t = db.tables[at]
    val n = t.cols.size
    if (ins.values.size != n) {
        return errorResult("wrong number of values")
    }
    val ints = LongArray(n)
    val texts = Array(n) { "" }
    for ((i, v) in ins.values.withIndex()) {
        val ok = when (val e = v.e) {
            is Expr.Num -> {
                ints[i] = e.value
                !t.cols[i].isText
            }
            is Expr.Str -> {
                texts[i] = e.text
                t.cols[i].isText
            }
            else -> false
        }
        if (!ok) {
            return errorResult("type mismatch in ${src.substring(v.start, v.end)}")
        }
    }
    addRow(t, ints, texts)
    return message("(1 rows inserted)")
}

private fun update(db: Db, q: Query): Result {
    val rows = matchingRows(db, q)
    val ns = q.outs.size
    val ints = LongArray(ns)
    val texts = Array(ns) { "" }
    for (row in rows) {
        // all new values from the old row first
        val x = newCtx(db, q, listOf(row))
        for ((i, o) in q.outs.withIndex()) {
            if (o.isText) {
                texts[i] = evalText(o.code, x)
            } else {
                ints[i] = evalInt(o.code, x)
            }
        }
        val t = db.tables[q.tables[0]]
        for ((i, o) in q.outs.withIndex()) {
            if (o.isText) {
                setText(t, row, q.setCols[i], texts[i])
            } else {
                setInt(t, row, q.setCols[i], ints[i])
            }
        }
    }
    return message("(${rows.size} rows updated)")
}

private fun delete(db: Db, q: Query): Result {
    val rows = matchingRows(db, q)
    val t = db.tables[q.tables[0]]
    for (row in rows) {
        deleteRow(t, row)
    }
    return message("(${rows.size} rows deleted)")
}

private fun createIndex(db: Db, c: CreateIndex): Result {
    val at = findTable(db, c.table)
    if (at < 0) {
        return errorResult("unknown table ${c.table}")
    }
    val t = db.tables[at]
    val col = colIndex(t, c.col)
    if (col < 0) {
        return errorResult("unknown column ${c.col}")
    }
    if (!createIndex(t, col)) {
        return errorResult("duplicate index")
    }
    return message("(index created)")
}

// Parses, plans and runs one statement.
fun execute(db: Db, src: String): Result {
    val parsed = parse(src)
    if (parsed.err.isNotEmpty()) {
        return errorResult(parsed.err)
    }
    return when (val s = parsed.stmt) {
        is Stmt.SelectStmt -> {
            val q = planSelect(db, s.s, src)
            if (q.err.isNotEmpty()) errorResult(q.err) else runSelect(db, q)
        }
        is Stmt.ExplainStmt -> {
            val q = planSelect(db, s.s, src)
            if (q.err.isNotEmpty()) errorResult(q.err) else Result().apply { lines = explain(db, q) }
        }
        is Stmt.InsertStmt -> insert(db, s.i, src)
        is Stmt.UpdateStmt -> {
            val q = planUpdate(db, s.u, src)
            if (q.err.isNotEmpty()) errorResult(q.err) else update(db, q)
        }
        is Stmt.DeleteStmt -> {
            val q = planDelete(db, s.d, src)
            if (q.err.isNotEmpty()) errorResult(q.err) else delete(db, q)
        }
        is Stmt.IndexStmt -> createIndex(db, s.c)
        Stmt.NoStmt -> errorResult("empty statement")
    }
}
