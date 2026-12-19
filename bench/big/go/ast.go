// Syntax tree of the statements.
package main

// operators of Unary and Binary nodes
const (
	OpAdd = iota + 1
	OpSub
	OpMul
	OpDiv
	OpMod
	OpEq
	OpNe
	OpLt
	OpLe
	OpGt
	OpGe
	OpAnd
	OpOr
	OpContains
	OpStarts
	OpNeg
	OpNot
)

// aggregate functions
const (
	AggCount = iota + 1
	AggSum
	AggMin
	AggMax
	AggAvg
)

// Expr is one of the expression kinds below.
type Expr interface{}

type Num struct{ V int64 }
type Str struct{ S string }
type Col struct{ Table, Col string } // table "" when not given
type Unary struct {
	Op int
	A  *Node
}
type Binary struct {
	Op   int
	A, B *Node
}
type Agg struct {
	Func int
	A    *Node
}
type CountStar struct{}

// An expression with the byte range of its source text.
type Node struct {
	E          Expr
	Start, End int
}

type Item struct {
	Expr  *Node
	Alias string // "" when there is none
	Text  string // source text of the item, without the alias
}

type Join struct {
	Table string
	Cond  *Node // Binary(OpEq, Col, Col)
}

type OrderItem struct {
	Name     string // output column name, or "" when given by position
	Position int64
	Desc     bool
}

type Select struct {
	Star     bool
	Items    []Item
	Table    string
	Joins    []Join
	HasWhere bool
	Cond     *Node
	Group    []*Node // Col nodes
	Order    []OrderItem
	HasLimit bool
	Limit    int64
}

type Assign struct {
	Col  string
	Expr *Node
}

type Insert struct {
	Table  string
	Values []*Node // Num or Str
}

type Update struct {
	Table    string
	Sets     []Assign
	HasWhere bool
	Cond     *Node
}

type Delete struct {
	Table    string
	HasWhere bool
	Cond     *Node
}

type CreateIndex struct {
	Table, Col string
}

// Stmt is *Select (with Explain set for EXPLAIN), *Insert, *Update, *Delete, *CreateIndex or nil.
type Stmt interface{}

type Explain struct{ S *Select }

func node(e Expr, start, end int) *Node {
	return &Node{E: e, Start: start, End: end}
}

// a placeholder for missing parts
func emptyNode() *Node {
	return &Node{E: Num{0}}
}

func newSelect() *Select {
	return &Select{Cond: emptyNode()}
}
