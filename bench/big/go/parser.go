// Recursive descent parser: statement text to syntax tree.
// After the first error the parser sees only the end token, so every loop stops quickly.
package main

import "fmt"

type parser struct {
	src  string
	toks []Token
	pos  int
	err  string
}

type Parsed struct {
	Stmt Stmt
	Err  string // "" when the statement is valid
}

func (p *parser) peek() *Token {
	if p.err != "" {
		return &p.toks[len(p.toks)-1]
	}
	return &p.toks[p.pos]
}

// records "unexpected TOKEN at N" for the current token, unless there is an error already
func (p *parser) fail() {
	if p.err == "" {
		t := &p.toks[p.pos]
		p.err = fmt.Sprintf("unexpected %s at %d", t.Text, t.Pos)
	}
}

func (p *parser) advance() {
	if p.err == "" && p.peek().Kind != TokEnd {
		p.pos++
	}
}

// end of the last token taken
func (p *parser) lastEnd() int {
	if p.pos == 0 {
		return 0
	}
	return p.toks[p.pos-1].End
}

func (p *parser) isKw(w string) bool {
	t := p.peek()
	return t.Kind == TokKeyword && t.Word == w
}

func (p *parser) isSym(s string) bool {
	t := p.peek()
	return t.Kind == TokSym && t.Text == s
}

func (p *parser) acceptKw(w string) bool {
	if p.isKw(w) {
		p.advance()
		return true
	}
	return false
}

func (p *parser) acceptSym(s string) bool {
	if p.isSym(s) {
		p.advance()
		return true
	}
	return false
}

func (p *parser) expectKw(w string) {
	if !p.acceptKw(w) {
		p.fail()
	}
}

func (p *parser) expectSym(s string) {
	if !p.acceptSym(s) {
		p.fail()
	}
}

func (p *parser) expectIdent() string {
	t := p.peek()
	if t.Kind == TokIdent {
		text := t.Text
		p.advance()
		return text
	}
	p.fail()
	return ""
}

func (p *parser) expectInt() int64 {
	t := p.peek()
	if t.Kind == TokNum {
		num := t.Num
		p.advance()
		return num
	}
	p.fail()
	return 0
}

// ---- expressions ----

// expr := and {OR and}
func (p *parser) expr() *Node {
	left := p.and()
	for p.acceptKw("OR") {
		right := p.and()
		left = node(Binary{OpOr, left, right}, left.Start, right.End)
	}
	return left
}

// and := not {AND not}
func (p *parser) and() *Node {
	left := p.not()
	for p.acceptKw("AND") {
		right := p.not()
		left = node(Binary{OpAnd, left, right}, left.Start, right.End)
	}
	return left
}

// not := NOT not | cmp
func (p *parser) not() *Node {
	start := p.peek().Pos
	if p.acceptKw("NOT") {
		inner := p.not()
		return node(Unary{OpNot, inner}, start, inner.End)
	}
	return p.cmp()
}

// the comparison operator at the current token, or 0
func (p *parser) cmpOp() int {
	t := p.peek()
	if t.Kind == TokKeyword {
		switch t.Word {
		case "CONTAINS":
			return OpContains
		case "STARTS":
			return OpStarts
		}
		return 0
	}
	if t.Kind != TokSym {
		return 0
	}
	switch t.Text {
	case "=":
		return OpEq
	case "!=":
		return OpNe
	case "<":
		return OpLt
	case "<=":
		return OpLe
	case ">":
		return OpGt
	case ">=":
		return OpGe
	}
	return 0
}

// cmp := sum [op sum]
func (p *parser) cmp() *Node {
	left := p.sum()
	op := p.cmpOp()
	if op == 0 {
		return left
	}
	p.advance()
	right := p.sum()
	return node(Binary{op, left, right}, left.Start, right.End)
}

// sum := prod {(+|-) prod}
func (p *parser) sum() *Node {
	left := p.prod()
	for {
		var op int
		if p.isSym("+") {
			op = OpAdd
		} else if p.isSym("-") {
			op = OpSub
		} else {
			break
		}
		p.advance()
		right := p.prod()
		left = node(Binary{op, left, right}, left.Start, right.End)
	}
	return left
}

// prod := unary {(*|/|%) unary}
func (p *parser) prod() *Node {
	left := p.unary()
	for {
		var op int
		if p.isSym("*") {
			op = OpMul
		} else if p.isSym("/") {
			op = OpDiv
		} else if p.isSym("%") {
			op = OpMod
		} else {
			break
		}
		p.advance()
		right := p.unary()
		left = node(Binary{op, left, right}, left.Start, right.End)
	}
	return left
}

// unary := - unary | atom
func (p *parser) unary() *Node {
	start := p.peek().Pos
	if p.acceptSym("-") {
		inner := p.unary()
		return node(Unary{OpNeg, inner}, start, inner.End)
	}
	return p.atom()
}

// colref := ident [. ident]
func (p *parser) colref() *Node {
	start := p.peek().Pos
	first := p.expectIdent()
	if p.acceptSym(".") {
		second := p.expectIdent()
		return node(Col{first, second}, start, p.lastEnd())
	}
	return node(Col{"", first}, start, p.lastEnd())
}

func aggFunc(w string) int {
	switch w {
	case "COUNT":
		return AggCount
	case "SUM":
		return AggSum
	case "MIN":
		return AggMin
	case "MAX":
		return AggMax
	case "AVG":
		return AggAvg
	}
	return 0
}

// atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
func (p *parser) atom() *Node {
	t := *p.peek()
	switch {
	case t.Kind == TokNum:
		p.advance()
		return node(Num{t.Num}, t.Pos, t.End)
	case t.Kind == TokStr:
		p.advance()
		return node(Str{t.Word}, t.Pos, t.End)
	case t.Kind == TokIdent:
		return p.colref()
	case t.Kind == TokKeyword && aggFunc(t.Word) != 0:
		f := aggFunc(t.Word)
		p.advance()
		p.expectSym("(")
		if f == AggCount && p.acceptSym("*") {
			p.expectSym(")")
			return node(CountStar{}, t.Pos, p.lastEnd())
		}
		arg := p.expr()
		p.expectSym(")")
		return node(Agg{f, arg}, t.Pos, p.lastEnd())
	}
	if p.acceptSym("(") {
		inner := p.expr()
		p.expectSym(")")
		return node(inner.E, t.Pos, p.lastEnd())
	}
	p.fail()
	return emptyNode()
}

// ---- statements ----

func (p *parser) item() Item {
	start := p.peek().Pos
	e := p.expr()
	text := p.src[start:max(start, p.lastEnd())]
	alias := ""
	if p.acceptKw("AS") {
		alias = p.expectIdent()
	}
	return Item{Expr: e, Alias: alias, Text: text}
}

// oitem := (ident | ident.ident | int) [ASC | DESC]
func (p *parser) orderItem() OrderItem {
	var o OrderItem
	if p.peek().Kind == TokNum {
		o.Position = p.expectInt()
	} else {
		o.Name = p.expectIdent()
		if p.acceptSym(".") {
			o.Name = o.Name + "." + p.expectIdent()
		}
	}
	if p.acceptKw("DESC") {
		o.Desc = true
	} else {
		p.acceptKw("ASC")
	}
	return o
}

func (p *parser) selectStmt() *Select {
	s := newSelect()
	p.expectKw("SELECT")
	if p.acceptSym("*") {
		s.Star = true
	} else {
		s.Items = append(s.Items, p.item())
		for p.acceptSym(",") {
			s.Items = append(s.Items, p.item())
		}
	}
	p.expectKw("FROM")
	s.Table = p.expectIdent()
	for p.acceptKw("JOIN") {
		name := p.expectIdent()
		p.expectKw("ON")
		left := p.colref()
		p.expectSym("=")
		right := p.colref()
		cond := node(Binary{OpEq, left, right}, left.Start, right.End)
		s.Joins = append(s.Joins, Join{Table: name, Cond: cond})
	}
	if p.acceptKw("WHERE") {
		s.HasWhere = true
		s.Cond = p.expr()
	}
	if p.acceptKw("GROUP") {
		p.expectKw("BY")
		s.Group = append(s.Group, p.colref())
		for p.acceptSym(",") {
			s.Group = append(s.Group, p.colref())
		}
	}
	if p.acceptKw("ORDER") {
		p.expectKw("BY")
		s.Order = append(s.Order, p.orderItem())
		for p.acceptSym(",") {
			s.Order = append(s.Order, p.orderItem())
		}
	}
	if p.acceptKw("LIMIT") {
		s.HasLimit = true
		s.Limit = p.expectInt()
	}
	return s
}

// literal := int | -int | 'text'
func (p *parser) literal() *Node {
	t := *p.peek()
	if t.Kind == TokStr {
		p.advance()
		return node(Str{t.Word}, t.Pos, t.End)
	}
	neg := p.acceptSym("-")
	v := p.expectInt()
	if neg {
		return node(Num{-v}, t.Pos, p.lastEnd())
	}
	return node(Num{v}, t.Pos, p.lastEnd())
}

func (p *parser) insert() *Insert {
	p.expectKw("INSERT")
	p.expectKw("INTO")
	name := p.expectIdent()
	p.expectKw("VALUES")
	p.expectSym("(")
	values := []*Node{p.literal()}
	for p.acceptSym(",") {
		values = append(values, p.literal())
	}
	p.expectSym(")")
	return &Insert{Table: name, Values: values}
}

func (p *parser) assign() Assign {
	col := p.expectIdent()
	p.expectSym("=")
	return Assign{Col: col, Expr: p.expr()}
}

func (p *parser) update() *Update {
	p.expectKw("UPDATE")
	name := p.expectIdent()
	p.expectKw("SET")
	sets := []Assign{p.assign()}
	for p.acceptSym(",") {
		sets = append(sets, p.assign())
	}
	u := &Update{Table: name, Sets: sets, Cond: emptyNode()}
	if p.acceptKw("WHERE") {
		u.HasWhere = true
		u.Cond = p.expr()
	}
	return u
}

func (p *parser) delete() *Delete {
	p.expectKw("DELETE")
	p.expectKw("FROM")
	name := p.expectIdent()
	d := &Delete{Table: name, Cond: emptyNode()}
	if p.acceptKw("WHERE") {
		d.HasWhere = true
		d.Cond = p.expr()
	}
	return d
}

func (p *parser) createIndex() *CreateIndex {
	p.expectKw("CREATE")
	p.expectKw("INDEX")
	p.expectKw("ON")
	name := p.expectIdent()
	p.expectSym("(")
	col := p.expectIdent()
	p.expectSym(")")
	return &CreateIndex{Table: name, Col: col}
}

// Parse parses one statement. An optional ";" may end it; nothing may follow.
func Parse(src string) Parsed {
	p := &parser{src: src, toks: Tokenize(src)}
	var stmt Stmt
	switch {
	case p.isKw("SELECT"):
		stmt = p.selectStmt()
	case p.acceptKw("EXPLAIN"):
		stmt = Explain{p.selectStmt()}
	case p.isKw("INSERT"):
		stmt = p.insert()
	case p.isKw("UPDATE"):
		stmt = p.update()
	case p.isKw("DELETE"):
		stmt = p.delete()
	case p.isKw("CREATE"):
		stmt = p.createIndex()
	default:
		p.fail()
	}
	p.acceptSym(";")
	if p.peek().Kind != TokEnd {
		p.fail()
	}
	return Parsed{Stmt: stmt, Err: p.err}
}
