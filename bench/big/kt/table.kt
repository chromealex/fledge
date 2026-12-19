// Tables stored column by column, with indexes from a key to the ascending rows that hold it.

class Column(val name: String, val isText: Boolean) {
    val ints = mutableListOf<Long>()    // used when the column holds integers
    val texts = mutableListOf<String>() // used when it holds text
}

// An index maps a key to the ascending list of live rows with that key.
class Index(val col: Int, val isText: Boolean) {
    val byInt = HashMap<Long, MutableList<Int>>()
    val byText = HashMap<String, MutableList<Int>>()
}

class Table(val name: String) {
    val cols = mutableListOf<Column>()
    val dead = mutableListOf<Boolean>() // one flag per row number
    var live = 0                        // number of rows that are not dead
    val indexes = mutableListOf<Index>()
}

class Db {
    val tables = mutableListOf<Table>()
}

fun addColumn(t: Table, name: String, isText: Boolean) {
    t.cols.add(Column(name, isText))
}

// position of a table in the database, -1 if there is none
fun findTable(db: Db, name: String) = db.tables.indexOfFirst { it.name == name }

// position of a column, -1 if there is none
fun colIndex(t: Table, name: String) = t.cols.indexOfFirst { it.name == name }

fun getInt(t: Table, row: Int, col: Int) = t.cols[col].ints[row]

fun getText(t: Table, row: Int, col: Int) = t.cols[col].texts[row]

// all live row numbers, ascending
fun liveRows(t: Table): MutableList<Int> {
    val rows = mutableListOf<Int>()
    for (r in t.dead.indices) {
        if (!t.dead[r]) {
            rows.add(r)
        }
    }
    return rows
}

// Appends a row. ints[i] is used for integer columns, texts[i] for text columns.
fun addRow(t: Table, ints: LongArray, texts: Array<String>): Int {
    val row = t.dead.size
    for ((i, c) in t.cols.withIndex()) {
        if (c.isText) {
            c.texts.add(texts[i])
        } else {
            c.ints.add(ints[i])
        }
    }
    t.dead.add(false)
    t.live++
    for (ix in t.indexes) {
        indexAdd(t.cols, ix, row)
    }
    return row
}

// ---- sorted row lists ----

// first position in the ascending list whose value is >= row
private fun lowerBound(list: List<Int>, row: Int): Int {
    var lo = 0
    var hi = list.size
    while (lo < hi) {
        val mid = (lo + hi) / 2
        if (list[mid] < row) {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    return lo
}

private fun insertSorted(list: MutableList<Int>, row: Int) {
    val n = list.size
    if (n == 0 || list[n - 1] < row) {
        list.add(row)
        return
    }
    list.add(lowerBound(list, row), row)
}

// removes row from the list; returns the new length
private fun removeSorted(list: MutableList<Int>, row: Int): Int {
    val at = lowerBound(list, row)
    if (at >= list.size || list[at] != row) {
        return list.size
    }
    list.removeAt(at)
    return list.size
}

// ---- indexes ----

// position of the index on a column in t.indexes, -1 if there is none
fun findIndex(t: Table, col: Int) = t.indexes.indexOfFirst { it.col == col }

private fun indexAdd(cols: List<Column>, ix: Index, row: Int) {
    val c = cols[ix.col]
    if (ix.isText) {
        val k = c.texts[row]
        val list = ix.byText[k]
        if (list != null) insertSorted(list, row) else ix.byText[k] = mutableListOf(row)
    } else {
        val k = c.ints[row]
        val list = ix.byInt[k]
        if (list != null) insertSorted(list, row) else ix.byInt[k] = mutableListOf(row)
    }
}

private fun indexRemove(cols: List<Column>, ix: Index, row: Int) {
    val c = cols[ix.col]
    if (ix.isText) {
        val k = c.texts[row]
        val list = ix.byText[k]
        if (list != null && removeSorted(list, row) == 0) {
            ix.byText.remove(k)
        }
    } else {
        val k = c.ints[row]
        val list = ix.byInt[k]
        if (list != null && removeSorted(list, row) == 0) {
            ix.byInt.remove(k)
        }
    }
}

// An index over the live rows of a column. Also used as the temporary hash table of a join.
fun buildIndex(t: Table, col: Int): Index {
    val ix = Index(col, t.cols[col].isText)
    for (r in t.dead.indices) {
        if (!t.dead[r]) {
            indexAdd(t.cols, ix, r)
        }
    }
    return ix
}

// Creates an index on a column; false if the column already has one.
fun createIndex(t: Table, col: Int): Boolean {
    if (findIndex(t, col) >= 0) {
        return false
    }
    t.indexes.add(buildIndex(t, col))
    return true
}

// The rows of an integer key; an empty list if there are none.
fun rowsOfInt(ix: Index, key: Long): List<Int> = ix.byInt[key] ?: emptyList()

fun rowsOfText(ix: Index, key: String): List<Int> = ix.byText[key] ?: emptyList()

// ---- changes ----

fun setInt(t: Table, row: Int, col: Int, v: Long) {
    if (t.cols[col].ints[row] == v) {
        return
    }
    val at = findIndex(t, col)
    if (at >= 0) {
        indexRemove(t.cols, t.indexes[at], row)
    }
    t.cols[col].ints[row] = v
    if (at >= 0) {
        indexAdd(t.cols, t.indexes[at], row)
    }
}

fun setText(t: Table, row: Int, col: Int, v: String) {
    if (t.cols[col].texts[row] == v) {
        return
    }
    val at = findIndex(t, col)
    if (at >= 0) {
        indexRemove(t.cols, t.indexes[at], row)
    }
    t.cols[col].texts[row] = v
    if (at >= 0) {
        indexAdd(t.cols, t.indexes[at], row)
    }
}

// Marks a row dead and takes it out of every index.
fun deleteRow(t: Table, row: Int) {
    if (t.dead[row]) {
        return
    }
    for (ix in t.indexes) {
        indexRemove(t.cols, ix, row)
    }
    t.dead[row] = true
    t.live--
}
