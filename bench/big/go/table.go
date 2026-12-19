// Tables stored column by column, with indexes from a key to the ascending rows that hold it.
package main

import "slices"

type Column struct {
	Name   string
	IsText bool
	Ints   []int64  // used when the column holds integers
	Texts  []string // used when it holds text
}

// An index maps a key to the ascending list of live rows with that key.
type Index struct {
	Col    int
	IsText bool
	ByInt  map[int64][]int
	ByText map[string][]int
}

type Table struct {
	Name    string
	Cols    []*Column
	Dead    []bool // one flag per row number
	Live    int    // number of rows that are not dead
	Indexes []*Index
}

type Db struct {
	Tables []*Table
}

func newDb() *Db { return &Db{} }

func newTable(name string) *Table { return &Table{Name: name} }

func addColumn(t *Table, name string, isText bool) {
	t.Cols = append(t.Cols, &Column{Name: name, IsText: isText})
}

// position of a table in the database, -1 if there is none
func findTable(db *Db, name string) int {
	return slices.IndexFunc(db.Tables, func(t *Table) bool { return t.Name == name })
}

// position of a column, -1 if there is none
func colIndex(t *Table, name string) int {
	return slices.IndexFunc(t.Cols, func(c *Column) bool { return c.Name == name })
}

func getInt(t *Table, row, col int) int64   { return t.Cols[col].Ints[row] }
func getText(t *Table, row, col int) string { return t.Cols[col].Texts[row] }

// all live row numbers, ascending
func liveRows(t *Table) []int {
	var rows []int
	for r, dead := range t.Dead {
		if !dead {
			rows = append(rows, r)
		}
	}
	return rows
}

// Appends a row. ints[i] is used for integer columns, texts[i] for text columns.
func addRow(t *Table, ints []int64, texts []string) int {
	row := len(t.Dead)
	for i, c := range t.Cols {
		if c.IsText {
			c.Texts = append(c.Texts, texts[i])
		} else {
			c.Ints = append(c.Ints, ints[i])
		}
	}
	t.Dead = append(t.Dead, false)
	t.Live++
	for _, ix := range t.Indexes {
		indexAdd(t.Cols, ix, row)
	}
	return row
}

// ---- sorted row lists ----

// first position in the ascending list whose value is >= row
func lowerBound(list []int, row int) int {
	lo, hi := 0, len(list)
	for lo < hi {
		mid := (lo + hi) / 2
		if list[mid] < row {
			lo = mid + 1
		} else {
			hi = mid
		}
	}
	return lo
}

func insertSorted(list []int, row int) []int {
	n := len(list)
	if n == 0 || list[n-1] < row {
		return append(list, row)
	}
	return slices.Insert(list, lowerBound(list, row), row)
}

// removes row from the list
func removeSorted(list []int, row int) []int {
	at := lowerBound(list, row)
	if at >= len(list) || list[at] != row {
		return list
	}
	return slices.Delete(list, at, at+1)
}

// ---- indexes ----

// position of the index on a column in t.Indexes, -1 if there is none
func findIndex(t *Table, col int) int {
	return slices.IndexFunc(t.Indexes, func(ix *Index) bool { return ix.Col == col })
}

func indexAdd(cols []*Column, ix *Index, row int) {
	c := cols[ix.Col]
	if ix.IsText {
		k := c.Texts[row]
		ix.ByText[k] = insertSorted(ix.ByText[k], row)
	} else {
		k := c.Ints[row]
		ix.ByInt[k] = insertSorted(ix.ByInt[k], row)
	}
}

func indexRemove(cols []*Column, ix *Index, row int) {
	c := cols[ix.Col]
	if ix.IsText {
		k := c.Texts[row]
		if list, ok := ix.ByText[k]; ok {
			if list = removeSorted(list, row); len(list) == 0 {
				delete(ix.ByText, k)
			} else {
				ix.ByText[k] = list
			}
		}
	} else {
		k := c.Ints[row]
		if list, ok := ix.ByInt[k]; ok {
			if list = removeSorted(list, row); len(list) == 0 {
				delete(ix.ByInt, k)
			} else {
				ix.ByInt[k] = list
			}
		}
	}
}

// An index over the live rows of a column. Also used as the temporary hash table of a join.
func buildIndex(t *Table, col int) *Index {
	ix := &Index{Col: col, IsText: t.Cols[col].IsText, ByInt: map[int64][]int{}, ByText: map[string][]int{}}
	for r, dead := range t.Dead {
		if !dead {
			indexAdd(t.Cols, ix, r)
		}
	}
	return ix
}

// Creates an index on a column; false if the column already has one.
func createIndex(t *Table, col int) bool {
	if findIndex(t, col) >= 0 {
		return false
	}
	t.Indexes = append(t.Indexes, buildIndex(t, col))
	return true
}

// The rows of a key; an empty list if there are none.
func rowsOfInt(ix *Index, key int64) []int   { return ix.ByInt[key] }
func rowsOfText(ix *Index, key string) []int { return ix.ByText[key] }

// ---- changes ----

func setInt(t *Table, row, col int, v int64) {
	if t.Cols[col].Ints[row] == v {
		return
	}
	at := findIndex(t, col)
	if at >= 0 {
		indexRemove(t.Cols, t.Indexes[at], row)
	}
	t.Cols[col].Ints[row] = v
	if at >= 0 {
		indexAdd(t.Cols, t.Indexes[at], row)
	}
}

func setText(t *Table, row, col int, v string) {
	if t.Cols[col].Texts[row] == v {
		return
	}
	at := findIndex(t, col)
	if at >= 0 {
		indexRemove(t.Cols, t.Indexes[at], row)
	}
	t.Cols[col].Texts[row] = v
	if at >= 0 {
		indexAdd(t.Cols, t.Indexes[at], row)
	}
}

// Marks a row dead and takes it out of every index.
func deleteRow(t *Table, row int) {
	if t.Dead[row] {
		return
	}
	for _, ix := range t.Indexes {
		indexRemove(t.Cols, ix, row)
	}
	t.Dead[row] = true
	t.Live--
}
