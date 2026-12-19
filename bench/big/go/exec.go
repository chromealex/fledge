// Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.
package main

import (
	"cmp"
	"fmt"
	"slices"
	"strconv"
	"strings"
)

// The result of one statement.
type Result struct {
	Err     string // "" when the statement worked
	IsTable bool   // SELECT: names, columns and order are set; else lines
	Lines   []string
	Names   []string
	IsText  []bool
	Ints    [][]int64  // per output column, used for integer columns
	Texts   [][]string // per output column, used for text columns
	Order   []int      // the rows of the result, after ORDER BY and LIMIT
}

// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
type ctx struct {
	tables  []*Table
	rows    []int // combinations, one row number per table, one after the other
	base    int   // where the current combination starts in rows, -1 for none
	aggs    []int64
	aggBase int
}

func errorResult(msg string) *Result { return &Result{Err: msg} }

func message(line string) *Result { return &Result{Lines: []string{line}} }

func rowCount(r *Result) int { return len(r.Order) }

// ---- expressions ----

func flag(b bool) int64 {
	if b {
		return 1
	}
	return 0
}

func arith(op int, a, b int64) int64 {
	switch op {
	case OpAdd:
		return a + b
	case OpSub:
		return a - b
	case OpMul:
		return a * b
	case OpDiv:
		if b == 0 {
			return 0
		}
		return a / b
	}
	if b == 0 {
		return 0
	}
	return a % b
}

func testCmp(op int, c int) int64 {
	switch op {
	case OpEq:
		return flag(c == 0)
	case OpNe:
		return flag(c != 0)
	case OpLt:
		return flag(c < 0)
	case OpLe:
		return flag(c <= 0)
	case OpGt:
		return flag(c > 0)
	}
	return flag(c >= 0)
}

func evalInt(c Code, x *ctx) int64 {
	switch c := c.(type) {
	case IntLit:
		return c.V
	case IntCol:
		if x.base < 0 {
			return 0
		}
		return x.tables[c.Slot].Cols[c.Col].Ints[x.rows[x.base+c.Slot]]
	case AggVal:
		return x.aggs[x.aggBase+c.I]
	case Neg:
		return -evalInt(c.A, x)
	case Not:
		return flag(evalInt(c.A, x) == 0)
	case And:
		return flag(evalInt(c.A, x) != 0 && evalInt(c.B, x) != 0)
	case Or:
		return flag(evalInt(c.A, x) != 0 || evalInt(c.B, x) != 0)
	case Arith:
		return arith(c.Op, evalInt(c.A, x), evalInt(c.B, x))
	case CmpInt:
		return testCmp(c.Op, cmp.Compare(evalInt(c.A, x), evalInt(c.B, x)))
	case CmpText:
		return testCmp(c.Op, strings.Compare(evalText(c.A, x), evalText(c.B, x)))
	case Contains:
		return flag(strings.Contains(evalText(c.A, x), evalText(c.B, x)))
	case Starts:
		return flag(strings.HasPrefix(evalText(c.A, x), evalText(c.B, x)))
	}
	return 0
}

func evalText(c Code, x *ctx) string {
	switch c := c.(type) {
	case TextLit:
		return c.S
	case TextCol:
		if x.base < 0 {
			return ""
		}
		return x.tables[c.Slot].Cols[c.Col].Texts[x.rows[x.base+c.Slot]]
	}
	return ""
}

// ---- rows ----

// rows of the first table: the rows of the chosen index key, or all live rows
func candidates(db *Db, q *Query) []int {
	t := db.Tables[q.Tables[0]]
	if !q.Access.UseIndex {
		return liveRows(t)
	}
	ix := t.Indexes[q.Access.Index]
	if q.Access.IsText {
		return slices.Clone(rowsOfText(ix, q.Access.KeyText))
	}
	return slices.Clone(rowsOfInt(ix, q.Access.KeyInt))
}

func newCtx(db *Db, q *Query, rows []int) *ctx {
	tables := make([]*Table, len(q.Tables))
	for i, at := range q.Tables {
		tables[i] = db.Tables[at]
	}
	return &ctx{tables: tables, rows: rows}
}

// Extends every combination of width w by the matching rows of the joined table.
func join(db *Db, q *Query, rows []int, w int, j *JoinPlan) []int {
	t := db.Tables[q.Tables[j.Slot]]
	// built even when the table has an index, as the Fledge version does
	ix := buildIndex(t, j.Col)
	if j.Index >= 0 {
		ix = t.Indexes[j.Index]
	}
	other := db.Tables[q.Tables[j.OtherSlot]].Cols[j.OtherCol]
	var out []int
	n := len(rows) / w
	for c := range n {
		base := c * w
		row := rows[base+j.OtherSlot]
		var matches []int
		if j.IsText {
			matches = rowsOfText(ix, other.Texts[row])
		} else {
			matches = rowsOfInt(ix, other.Ints[row])
		}
		for _, m := range matches {
			out = append(out, rows[base:base+w]...)
			out = append(out, m)
		}
	}
	return out
}

// Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
func matchingRows(db *Db, q *Query) []int {
	rows := candidates(db, q)
	if !q.HasFilter {
		return rows
	}
	x := newCtx(db, q, rows)
	var out []int
	for i, row := range rows {
		x.base = i
		if evalInt(q.Filter, x) != 0 {
			out = append(out, row)
		}
	}
	return out
}

// ---- SELECT ----

func addColumns(q *Query, r *Result) {
	r.IsTable = true
	for _, o := range q.Outs {
		r.Names = append(r.Names, o.Name)
		r.IsText = append(r.IsText, o.IsText)
		r.Ints = append(r.Ints, nil)
		r.Texts = append(r.Texts, nil)
	}
}

func emitRow(q *Query, r *Result, x *ctx) {
	for i, o := range q.Outs {
		if o.IsText {
			r.Texts[i] = append(r.Texts[i], evalText(o.Code, x))
		} else {
			r.Ints[i] = append(r.Ints[i], evalInt(o.Code, x))
		}
	}
}

// the GROUP BY values of the current combination as one text
func groupKey(q *Query, x *ctx) string {
	var key strings.Builder
	for i, g := range q.Group {
		if q.GroupText[i] {
			s := evalText(g, x)
			fmt.Fprintf(&key, "%d:%s;", len(s), s)
		} else {
			key.WriteString(strconv.FormatInt(evalInt(g, x), 10))
			key.WriteByte(';')
		}
	}
	return key.String()
}

// Groups the combinations at bases and emits one output row per group; returns the number of groups.
func grouped(q *Query, r *Result, x *ctx, bases []int) int {
	na := len(q.Aggs)
	var firsts []int
	ids := map[string]int{}
	var cnt, total, low, high []int64
	grow := func() {
		cnt = append(cnt, make([]int64, na)...)
		total = append(total, make([]int64, na)...)
		low = append(low, make([]int64, na)...)
		high = append(high, make([]int64, na)...)
	}
	if len(q.Group) == 0 {
		first := -1
		if len(bases) > 0 {
			first = bases[0]
		}
		firsts = append(firsts, first)
		grow()
	}
	for _, b := range bases {
		x.base = b
		g := 0
		if len(q.Group) > 0 {
			key := groupKey(q, x)
			if at, ok := ids[key]; ok {
				g = at
			} else {
				g = len(firsts)
				ids[key] = g
				firsts = append(firsts, b)
				grow()
			}
		}
		for a, spec := range q.Aggs {
			at := g*na + a
			cnt[at]++
			if spec.Func != AggCount {
				v := evalInt(spec.Arg, x)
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
	values := make([]int64, 0, len(cnt))
	for at := range cnt {
		var v int64
		switch f := q.Aggs[at%na].Func; {
		case f == AggCount:
			v = cnt[at]
		case f == AggSum:
			v = total[at]
		case f == AggMin:
			v = low[at]
		case f == AggMax:
			v = high[at]
		case cnt[at] > 0:
			v = total[at] / cnt[at]
		}
		values = append(values, v)
	}
	x.aggs = values
	for g, first := range firsts {
		x.base = first
		x.aggBase = g * na
		emitRow(q, r, x)
	}
	return len(firsts)
}

// the order of output rows a and b by the sort keys (negative when a comes first)
func compareRows(r *Result, keys []SortKey, a, b int) int {
	for _, k := range keys {
		var c int
		if r.IsText[k.Col] {
			c = strings.Compare(r.Texts[k.Col][a], r.Texts[k.Col][b])
		} else {
			c = cmp.Compare(r.Ints[k.Col][a], r.Ints[k.Col][b])
		}
		if c != 0 {
			if k.Desc {
				return -c
			}
			return c
		}
	}
	return 0
}

func runSelect(db *Db, q *Query) *Result {
	r := &Result{}
	addColumns(q, r)
	rows := candidates(db, q)
	w := 1
	for i := range q.Joins {
		rows = join(db, q, rows, w, &q.Joins[i])
		w++
	}
	x := newCtx(db, q, rows)
	var bases []int
	for c := range len(rows) / w {
		x.base = c * w
		if !q.HasFilter || evalInt(q.Filter, x) != 0 {
			bases = append(bases, c*w)
		}
	}
	var n int
	if q.Grouped {
		n = grouped(q, r, x, bases)
	} else {
		for _, b := range bases {
			x.base = b
			emitRow(q, r, x)
		}
		n = len(bases)
	}
	order := make([]int, n)
	for i := range order {
		order[i] = i
	}
	if len(q.Keys) > 0 {
		slices.SortStableFunc(order, func(a, b int) int { return compareRows(r, q.Keys, a, b) })
	}
	if q.HasLimit && int64(n) > q.Limit {
		order = order[:max(int(q.Limit), 0)]
	}
	r.Order = order
	return r
}

// ---- changes ----

func insertRow(db *Db, ins *Insert, src string) *Result {
	at := findTable(db, ins.Table)
	if at < 0 {
		return errorResult("unknown table " + ins.Table)
	}
	t := db.Tables[at]
	n := len(t.Cols)
	if len(ins.Values) != n {
		return errorResult("wrong number of values")
	}
	ints := make([]int64, n)
	texts := make([]string, n)
	for i, v := range ins.Values {
		ok := false
		switch e := v.E.(type) {
		case Num:
			ints[i] = e.V
			ok = !t.Cols[i].IsText
		case Str:
			texts[i] = e.S
			ok = t.Cols[i].IsText
		}
		if !ok {
			return errorResult("type mismatch in " + src[v.Start:v.End])
		}
	}
	addRow(t, ints, texts)
	return message("(1 rows inserted)")
}

func updateRows(db *Db, q *Query) *Result {
	rows := matchingRows(db, q)
	ns := len(q.Outs)
	ints := make([]int64, ns)
	texts := make([]string, ns)
	for _, row := range rows {
		// all new values from the old row first
		x := newCtx(db, q, []int{row})
		for i, o := range q.Outs {
			if o.IsText {
				texts[i] = evalText(o.Code, x)
			} else {
				ints[i] = evalInt(o.Code, x)
			}
		}
		t := db.Tables[q.Tables[0]]
		for i, o := range q.Outs {
			if o.IsText {
				setText(t, row, q.SetCols[i], texts[i])
			} else {
				setInt(t, row, q.SetCols[i], ints[i])
			}
		}
	}
	return message(fmt.Sprintf("(%d rows updated)", len(rows)))
}

func deleteRows(db *Db, q *Query) *Result {
	rows := matchingRows(db, q)
	t := db.Tables[q.Tables[0]]
	for _, row := range rows {
		deleteRow(t, row)
	}
	return message(fmt.Sprintf("(%d rows deleted)", len(rows)))
}

func createIndexStmt(db *Db, c *CreateIndex) *Result {
	at := findTable(db, c.Table)
	if at < 0 {
		return errorResult("unknown table " + c.Table)
	}
	t := db.Tables[at]
	col := colIndex(t, c.Col)
	if col < 0 {
		return errorResult("unknown column " + c.Col)
	}
	if !createIndex(t, col) {
		return errorResult("duplicate index")
	}
	return message("(index created)")
}

// Execute parses, plans and runs one statement.
func Execute(db *Db, src string) *Result {
	parsed := Parse(src)
	if parsed.Err != "" {
		return errorResult(parsed.Err)
	}
	switch s := parsed.Stmt.(type) {
	case *Select:
		q := planSelect(db, s, src)
		if q.Err != "" {
			return errorResult(q.Err)
		}
		return runSelect(db, q)
	case Explain:
		q := planSelect(db, s.S, src)
		if q.Err != "" {
			return errorResult(q.Err)
		}
		return &Result{Lines: explain(db, q)}
	case *Insert:
		return insertRow(db, s, src)
	case *Update:
		q := planUpdate(db, s, src)
		if q.Err != "" {
			return errorResult(q.Err)
		}
		return updateRows(db, q)
	case *Delete:
		q := planDelete(db, s, src)
		if q.Err != "" {
			return errorResult(q.Err)
		}
		return deleteRows(db, q)
	case *CreateIndex:
		return createIndexStmt(db, s)
	}
	return errorResult("empty statement")
}
