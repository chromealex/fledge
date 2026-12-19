// Binds names of a statement to tables and columns, checks types and picks the access path.
package main

import (
	"fmt"
	"slices"
	"strconv"
)

// Code is an expression with columns resolved and types checked: one of the kinds below.
type Code interface{}

type IntLit struct{ V int64 }
type TextLit struct{ S string }
type IntCol struct{ Slot, Col int } // slot of the table in the query, column
type TextCol struct{ Slot, Col int }
type AggVal struct{ I int } // value of the aggregate with this number in the current group
type Neg struct{ A Code }
type Not struct{ A Code }
type And struct{ A, B Code }
type Or struct{ A, B Code }
type Arith struct { // OpAdd .. OpMod
	Op   int
	A, B Code
}
type CmpInt struct { // OpEq .. OpGe
	Op   int
	A, B Code
}
type CmpText struct {
	Op   int
	A, B Code
}
type Contains struct{ A, B Code }
type Starts struct{ A, B Code }

type Bound struct {
	Code   Code
	IsText bool
}

type AggSpec struct {
	Func int  // Agg*
	Arg  Code // not used by COUNT
}

// where the rows of the first table come from
type Access struct {
	UseIndex bool
	Index    int // position in the table's indexes
	Col      int
	IsText   bool
	KeyInt   int64
	KeyText  string
}

type JoinPlan struct {
	Slot      int // slot of the joined table
	Col       int // its ON column
	OtherSlot int // the earlier table of the ON condition
	OtherCol  int
	IsText    bool
	Index     int // index of the joined table on Col, or -1 for a temporary hash table
}

type OutCol struct {
	Name   string
	Code   Code
	IsText bool
}

type SortKey struct {
	Col  int // output column
	Desc bool
}

type Query struct {
	Err       string
	Tables    []int // positions in the database: FROM table, then the joined ones (the slots)
	Names     []string
	Access    Access
	Joins     []JoinPlan
	HasFilter bool
	Filter    Code
	Group     []Code
	GroupText []bool
	Grouped   bool // GROUP BY or aggregates: output rows are groups
	Aggs      []AggSpec
	Outs      []OutCol // output columns; for UPDATE the new values
	SetCols   []int    // UPDATE: the column each of Outs goes to
	Keys      []SortKey
	HasLimit  bool
	Limit     int64
}

type binder struct {
	src     string
	db      *Db
	tables  []int
	names   []string
	visible int // only the first slots can be named (ON conditions)
	aggsOk  bool
	inAgg   bool
	aggs    []AggSpec
	err     string
}

type colPos struct {
	slot, col int
	isText    bool
}

func newQuery() *Query {
	return &Query{Filter: IntLit{1}}
}

func newBinder(src string, db *Db, q *Query) *binder {
	return &binder{src: src, db: db, tables: slices.Clone(q.Tables), names: slices.Clone(q.Names), visible: len(q.Tables)}
}

func bad() Bound { return Bound{IntLit{0}, false} }

func colName(qual, col string) string {
	if qual == "" {
		return col
	}
	return qual + "." + col
}

func colCode(p colPos) Code {
	if p.isText {
		return TextCol{p.slot, p.col}
	}
	return IntCol{p.slot, p.col}
}

func (b *binder) table(slot int) *Table { return b.db.Tables[b.tables[slot]] }

func (b *binder) fail(msg string) {
	if b.err == "" {
		b.err = msg
	}
}

func (b *binder) textOf(n *Node) string { return b.src[n.Start:n.End] }

func (b *binder) mismatch(n *Node) { b.fail("type mismatch in " + b.textOf(n)) }

// Finds a column: table.col, or col alone if exactly one visible table has it.
func (b *binder) resolve(qual, col string) (colPos, bool) {
	if qual != "" {
		for s := 0; s < b.visible; s++ {
			if b.names[s] == qual {
				t := b.table(s)
				ci := colIndex(t, col)
				if ci < 0 {
					break
				}
				return colPos{s, ci, t.Cols[ci].IsText}, true
			}
		}
		b.fail("unknown column " + colName(qual, col))
		return colPos{}, false
	}
	fs, fc, count := -1, -1, 0
	for s := 0; s < b.visible; s++ {
		if ci := colIndex(b.table(s), col); ci >= 0 {
			count++
			if fs < 0 {
				fs, fc = s, ci
			}
		}
	}
	if count == 0 {
		b.fail("unknown column " + col)
		return colPos{}, false
	}
	if count > 1 {
		b.fail("ambiguous column " + col)
		return colPos{}, false
	}
	return colPos{fs, fc, b.table(fs).Cols[fc].IsText}, true
}

func (b *binder) aggregate(n *Node, fn int, arg *Node) Bound {
	if !b.aggsOk || b.inAgg {
		b.fail("aggregate not allowed here")
		return bad()
	}
	var code Code = IntLit{0}
	if arg != nil {
		b.inAgg = true
		x := b.bind(arg)
		b.inAgg = false
		if b.err != "" {
			return bad()
		}
		if x.IsText && fn != AggCount {
			b.mismatch(n)
			return bad()
		}
		code = x.Code
	}
	b.aggs = append(b.aggs, AggSpec{fn, code})
	return Bound{AggVal{len(b.aggs) - 1}, false}
}

func (b *binder) binary(n *Node, op int, l, r Bound) Bound {
	if op == OpContains || op == OpStarts {
		if !l.IsText || !r.IsText {
			b.mismatch(n)
			return bad()
		}
		if op == OpContains {
			return Bound{Contains{l.Code, r.Code}, false}
		}
		return Bound{Starts{l.Code, r.Code}, false}
	}
	if op >= OpEq && op <= OpGe {
		if l.IsText != r.IsText {
			b.mismatch(n)
			return bad()
		}
		if l.IsText {
			return Bound{CmpText{op, l.Code, r.Code}, false}
		}
		return Bound{CmpInt{op, l.Code, r.Code}, false}
	}
	// arithmetic, AND, OR: integers only
	if l.IsText || r.IsText {
		b.mismatch(n)
		return bad()
	}
	switch op {
	case OpAnd:
		return Bound{And{l.Code, r.Code}, false}
	case OpOr:
		return Bound{Or{l.Code, r.Code}, false}
	}
	return Bound{Arith{op, l.Code, r.Code}, false}
}

// Binds an expression; on an error b.err is set and the result is a placeholder.
func (b *binder) bind(n *Node) Bound {
	if b.err != "" {
		return bad()
	}
	switch e := n.E.(type) {
	case Num:
		return Bound{IntLit{e.V}, false}
	case Str:
		return Bound{TextLit{e.S}, true}
	case Col:
		p, ok := b.resolve(e.Table, e.Col)
		if !ok {
			return bad()
		}
		return Bound{colCode(p), p.isText}
	case Unary:
		x := b.bind(e.A)
		if b.err != "" {
			return bad()
		}
		if x.IsText {
			b.mismatch(n)
			return bad()
		}
		if e.Op == OpNeg {
			return Bound{Neg{x.Code}, false}
		}
		return Bound{Not{x.Code}, false}
	case Binary:
		l := b.bind(e.A)
		r := b.bind(e.B)
		if b.err != "" {
			return bad()
		}
		return b.binary(n, e.Op, l, r)
	case Agg:
		return b.aggregate(n, e.Func, e.A)
	case CountStar:
		return b.aggregate(n, AggCount, nil)
	}
	return bad()
}

// Binds a WHERE condition, which must be an integer.
func (b *binder) bindCond(n *Node) Code {
	b.aggsOk = false
	x := b.bind(n)
	if b.err == "" && x.IsText {
		b.mismatch(n)
	}
	return x.Code
}

func addTable(q *Query, db *Db, name string) bool {
	at := findTable(db, name)
	if at < 0 {
		q.Err = "unknown table " + name
		return false
	}
	q.Tables = append(q.Tables, at)
	q.Names = append(q.Names, name)
	return true
}

// ---- access path ----

// the conjuncts of a chain of AND, in source order
func conjuncts(n *Node, out []*Node) []*Node {
	if e, ok := n.E.(Binary); ok && e.Op == OpAnd {
		out = conjuncts(e.A, out)
		return conjuncts(e.B, out)
	}
	return append(out, n)
}

// Uses an index for "col = literal" when col is an indexed column of the first table.
func tryIndex(b *binder, q *Query, col, lit *Node) bool {
	c, ok := col.E.(Col)
	if !ok {
		return false
	}
	var keyInt int64
	keyText := ""
	switch l := lit.E.(type) {
	case Num:
		keyInt = l.V
	case Str:
		keyText = l.S
	default:
		return false
	}
	p, ok := b.resolve(c.Table, c.Col)
	if !ok || p.slot != 0 {
		return false
	}
	at := findIndex(b.table(0), p.col)
	if at < 0 {
		return false
	}
	q.Access = Access{UseIndex: true, Index: at, Col: p.col, IsText: p.isText, KeyInt: keyInt, KeyText: keyText}
	return true
}

func chooseAccess(b *binder, q *Query, hasWhere bool, cond *Node) {
	if !hasWhere {
		return
	}
	for _, n := range conjuncts(cond, nil) {
		if e, ok := n.E.(Binary); ok && e.Op == OpEq && (tryIndex(b, q, e.A, e.B) || tryIndex(b, q, e.B, e.A)) {
			return
		}
	}
}

// ---- statements ----

func planJoin(b *binder, q *Query, k int, j *Join) {
	slot := k + 1
	b.visible = slot + 1
	b.aggsOk = false
	var lq, lc, rq, rc, rightText string
	if e, ok := j.Cond.E.(Binary); ok {
		if c, ok := e.A.E.(Col); ok {
			lq, lc = c.Table, c.Col
		}
		if c, ok := e.B.E.(Col); ok {
			rq, rc = c.Table, c.Col
		}
		rightText = b.textOf(e.B)
	}
	lp, ok := b.resolve(lq, lc)
	if !ok {
		return
	}
	rp, ok := b.resolve(rq, rc)
	if !ok {
		return
	}
	mine, other := lp, rp
	if rp.slot == slot && lp.slot < slot {
		mine, other = rp, lp
	} else if !(lp.slot == slot && rp.slot < slot) {
		b.fail("unknown column " + rightText)
		return
	}
	if mine.isText != other.isText {
		b.mismatch(j.Cond)
		return
	}
	q.Joins = append(q.Joins, JoinPlan{Slot: slot, Col: mine.col, OtherSlot: other.slot, OtherCol: other.col,
		IsText: mine.isText, Index: findIndex(b.table(slot), mine.col)})
}

func planOrder(q *Query, s *Select) {
	for _, o := range s.Order {
		col := -1
		if o.Name == "" {
			if o.Position >= 1 && o.Position <= int64(len(q.Outs)) {
				col = int(o.Position) - 1
			}
		} else {
			col = slices.IndexFunc(q.Outs, func(out OutCol) bool { return out.Name == o.Name })
		}
		if col < 0 {
			if o.Name == "" {
				q.Err = fmt.Sprintf("unknown column %d", o.Position)
			} else {
				q.Err = "unknown column " + o.Name
			}
			return
		}
		q.Keys = append(q.Keys, SortKey{col, o.Desc})
	}
}

// Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
func planSelect(db *Db, s *Select, src string) *Query {
	q := newQuery()
	if !addTable(q, db, s.Table) {
		return q
	}
	for _, j := range s.Joins {
		if !addTable(q, db, j.Table) {
			return q
		}
	}
	b := newBinder(src, db, q)
	if s.Star {
		for slot, at := range q.Tables {
			t := db.Tables[at]
			for ci, c := range t.Cols {
				p := colPos{slot, ci, c.IsText}
				q.Outs = append(q.Outs, OutCol{t.Name + "." + c.Name, colCode(p), p.isText})
			}
		}
	} else {
		for _, it := range s.Items {
			b.aggsOk = true
			x := b.bind(it.Expr)
			name := it.Alias
			if name == "" {
				name = it.Text
			}
			q.Outs = append(q.Outs, OutCol{name, x.Code, x.IsText})
		}
	}
	for k := range s.Joins {
		if b.err == "" {
			planJoin(b, q, k, &s.Joins[k])
		}
	}
	b.visible = len(q.Tables)
	if s.HasWhere {
		q.HasFilter = true
		q.Filter = b.bindCond(s.Cond)
	}
	for _, g := range s.Group {
		b.aggsOk = false
		x := b.bind(g)
		q.Group = append(q.Group, x.Code)
		q.GroupText = append(q.GroupText, x.IsText)
	}
	if b.err != "" {
		q.Err = b.err
		return q
	}
	q.Aggs = b.aggs
	b.aggs = nil
	q.Grouped = len(q.Group) > 0 || len(q.Aggs) > 0
	planOrder(q, s)
	if q.Err != "" {
		return q
	}
	q.HasLimit = s.HasLimit
	q.Limit = s.Limit
	chooseAccess(b, q, s.HasWhere, s.Cond)
	return q
}

// Plans UPDATE: Outs[i] is the new value of column SetCols[i].
func planUpdate(db *Db, u *Update, src string) *Query {
	q := newQuery()
	if !addTable(q, db, u.Table) {
		return q
	}
	b := newBinder(src, db, q)
	t := db.Tables[q.Tables[0]]
	for _, a := range u.Sets {
		ci := colIndex(t, a.Col)
		if ci < 0 {
			b.fail("unknown column " + a.Col)
			break
		}
		b.aggsOk = false
		x := b.bind(a.Expr)
		if b.err == "" && x.IsText != t.Cols[ci].IsText {
			b.mismatch(a.Expr)
		}
		q.Outs = append(q.Outs, OutCol{a.Col, x.Code, x.IsText})
		q.SetCols = append(q.SetCols, ci)
	}
	if u.HasWhere {
		q.HasFilter = true
		q.Filter = b.bindCond(u.Cond)
	}
	if b.err != "" {
		q.Err = b.err
		return q
	}
	chooseAccess(b, q, u.HasWhere, u.Cond)
	return q
}

func planDelete(db *Db, d *Delete, src string) *Query {
	q := newQuery()
	if !addTable(q, db, d.Table) {
		return q
	}
	b := newBinder(src, db, q)
	if d.HasWhere {
		q.HasFilter = true
		q.Filter = b.bindCond(d.Cond)
	}
	if b.err != "" {
		q.Err = b.err
		return q
	}
	chooseAccess(b, q, d.HasWhere, d.Cond)
	return q
}

// The lines EXPLAIN prints.
func explain(db *Db, q *Query) []string {
	var lines []string
	t := db.Tables[q.Tables[0]]
	if q.Access.UseIndex {
		value := strconv.FormatInt(q.Access.KeyInt, 10)
		if q.Access.IsText {
			value = "'" + q.Access.KeyText + "'"
		}
		lines = append(lines, fmt.Sprintf("index %s.%s = %s", t.Name, t.Cols[q.Access.Col].Name, value))
	} else {
		lines = append(lines, "scan "+t.Name)
	}
	for _, j := range q.Joins {
		jt := db.Tables[q.Tables[j.Slot]]
		how := "hash"
		if j.Index >= 0 {
			how = "index"
		}
		lines = append(lines, fmt.Sprintf("join %s by %s %s.%s", jt.Name, how, jt.Name, jt.Cols[j.Col].Name))
	}
	if q.HasFilter {
		lines = append(lines, "filter")
	}
	if len(q.Group) > 0 {
		lines = append(lines, fmt.Sprintf("group by %d columns", len(q.Group)))
	} else if len(q.Aggs) > 0 {
		lines = append(lines, "aggregate")
	}
	if len(q.Keys) > 0 {
		lines = append(lines, fmt.Sprintf("sort by %d keys", len(q.Keys)))
	}
	if q.HasLimit {
		lines = append(lines, fmt.Sprintf("limit %d", q.Limit))
	}
	return lines
}
