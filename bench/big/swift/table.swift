// Tables stored column by column, with indexes from a key to the ascending rows that hold it.

final class Column {
    let name: String
    let isText: Bool
    var ints: [Int] = []     // used when the column holds integers
    var texts: [String] = [] // used when it holds text

    init(name: String, isText: Bool) {
        self.name = name
        self.isText = isText
    }
}

// An index maps a key to the ascending list of live rows with that key.
final class Index {
    let col: Int
    let isText: Bool
    var byInt: [Int: [Int]] = [:]
    var byText: [String: [Int]] = [:]

    init(col: Int, isText: Bool) {
        self.col = col
        self.isText = isText
    }

    // The rows of a key; an empty list if there are none.
    func rows(of key: Int) -> [Int] { byInt[key] ?? [] }
    func rows(of key: String) -> [Int] { byText[key] ?? [] }
}

final class Table {
    let name: String
    var cols: [Column] = []
    var dead: [Bool] = [] // one flag per row number
    var live = 0          // number of rows that are not dead
    var indexes: [Index] = []

    init(name: String) {
        self.name = name
    }

    func addColumn(_ name: String, isText: Bool) {
        cols.append(Column(name: name, isText: isText))
    }

    // position of a column
    func colIndex(_ name: String) -> Int? {
        cols.firstIndex { $0.name == name }
    }

    func int(_ row: Int, _ col: Int) -> Int { cols[col].ints[row] }
    func text(_ row: Int, _ col: Int) -> String { cols[col].texts[row] }

    // all live row numbers, ascending
    func liveRows() -> [Int] {
        var rows: [Int] = []
        for r in 0..<dead.count where !dead[r] {
            rows.append(r)
        }
        return rows
    }

    // Appends a row. ints[i] is used for integer columns, texts[i] for text columns.
    @discardableResult
    func addRow(_ ints: [Int], _ texts: [String]) -> Int {
        let row = dead.count
        for (i, c) in cols.enumerated() {
            if c.isText {
                c.texts.append(texts[i])
            } else {
                c.ints.append(ints[i])
            }
        }
        dead.append(false)
        live += 1
        for ix in indexes {
            indexAdd(ix, row)
        }
        return row
    }

    // ---- indexes ----

    // position of the index on a column in indexes
    func findIndex(_ col: Int) -> Int? {
        indexes.firstIndex { $0.col == col }
    }

    func indexAdd(_ ix: Index, _ row: Int) {
        let c = cols[ix.col]
        if ix.isText {
            insertSorted(&ix.byText[c.texts[row], default: []], row)
        } else {
            insertSorted(&ix.byInt[c.ints[row], default: []], row)
        }
    }

    func indexRemove(_ ix: Index, _ row: Int) {
        let c = cols[ix.col]
        if ix.isText {
            let k = c.texts[row]
            if ix.byText[k] != nil && removeSorted(&ix.byText[k]!, row) == 0 {
                ix.byText[k] = nil
            }
        } else {
            let k = c.ints[row]
            if ix.byInt[k] != nil && removeSorted(&ix.byInt[k]!, row) == 0 {
                ix.byInt[k] = nil
            }
        }
    }

    // An index over the live rows of a column. Also used as the temporary hash table of a join.
    func buildIndex(_ col: Int) -> Index {
        let ix = Index(col: col, isText: cols[col].isText)
        for r in 0..<dead.count where !dead[r] {
            indexAdd(ix, r)
        }
        return ix
    }

    // Creates an index on a column; false if the column already has one.
    @discardableResult
    func createIndex(_ col: Int) -> Bool {
        if findIndex(col) != nil {
            return false
        }
        indexes.append(buildIndex(col))
        return true
    }

    // ---- changes ----

    func setInt(_ row: Int, _ col: Int, _ v: Int) {
        if cols[col].ints[row] == v {
            return
        }
        let at = findIndex(col)
        if let a = at { indexRemove(indexes[a], row) }
        cols[col].ints[row] = v
        if let a = at { indexAdd(indexes[a], row) }
    }

    func setText(_ row: Int, _ col: Int, _ v: String) {
        if cols[col].texts[row] == v {
            return
        }
        let at = findIndex(col)
        if let a = at { indexRemove(indexes[a], row) }
        cols[col].texts[row] = v
        if let a = at { indexAdd(indexes[a], row) }
    }

    // Marks a row dead and takes it out of every index.
    func deleteRow(_ row: Int) {
        if dead[row] {
            return
        }
        for ix in indexes {
            indexRemove(ix, row)
        }
        dead[row] = true
        live -= 1
    }
}

final class Db {
    var tables: [Table] = []

    // position of a table in the database
    func findTable(_ name: String) -> Int? {
        tables.firstIndex { $0.name == name }
    }
}

// ---- sorted row lists ----

// first position in the ascending list whose value is >= row
func lowerBound(_ list: [Int], _ row: Int) -> Int {
    var lo = 0
    var hi = list.count
    while lo < hi {
        let mid = (lo + hi) / 2
        if list[mid] < row {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    return lo
}

func insertSorted(_ list: inout [Int], _ row: Int) {
    if list.isEmpty || list[list.count - 1] < row {
        list.append(row)
        return
    }
    list.insert(row, at: lowerBound(list, row))
}

// removes row from the list; returns the new length
func removeSorted(_ list: inout [Int], _ row: Int) -> Int {
    let at = lowerBound(list, row)
    if at >= list.count || list[at] != row {
        return list.count
    }
    list.remove(at: at)
    return list.count
}
