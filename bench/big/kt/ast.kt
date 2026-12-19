// Syntax tree of the statements.

// operators of Unary and Binary nodes
const val OP_ADD = 1
const val OP_SUB = 2
const val OP_MUL = 3
const val OP_DIV = 4
const val OP_MOD = 5
const val OP_EQ = 6
const val OP_NE = 7
const val OP_LT = 8
const val OP_LE = 9
const val OP_GT = 10
const val OP_GE = 11
const val OP_AND = 12
const val OP_OR = 13
const val OP_CONTAINS = 14
const val OP_STARTS = 15
const val OP_NEG = 16
const val OP_NOT = 17

// aggregate functions
const val AGG_COUNT = 1
const val AGG_SUM = 2
const val AGG_MIN = 3
const val AGG_MAX = 4
const val AGG_AVG = 5

sealed interface Expr {
    data class Num(val value: Long) : Expr
    data class Str(val text: String) : Expr
    data class Col(val table: String, val name: String) : Expr // table is "" when not given
    data class Unary(val op: Int, val a: Node) : Expr
    data class Binary(val op: Int, val a: Node, val b: Node) : Expr
    data class Agg(val func: Int, val arg: Node) : Expr
    data object CountStar : Expr
}

// An expression with the byte range of its source text.
data class Node(val e: Expr, val start: Int, val end: Int)

// a placeholder for missing parts
fun emptyNode() = Node(Expr.Num(0), 0, 0)

class Item(val expr: Node, val alias: String, val text: String) // alias "" when there is none; text without the alias

class Join(val table: String, val cond: Node) // cond: Binary(OP_EQ, Col, Col)

class OrderItem {
    var name = "" // output column name, or "" when given by position
    var position = 0L
    var desc = false
}

class Select {
    var star = false
    val items = mutableListOf<Item>()
    var table = ""
    val joins = mutableListOf<Join>()
    var hasWhere = false
    var cond = emptyNode()
    val group = mutableListOf<Node>() // Col nodes
    val order = mutableListOf<OrderItem>()
    var hasLimit = false
    var limit = 0L
}

class Assign(val col: String, val expr: Node)

class Insert(val table: String, val values: List<Node>) // Num or Str

class Update(val table: String) {
    val sets = mutableListOf<Assign>()
    var hasWhere = false
    var cond = emptyNode()
}

class Delete(val table: String) {
    var hasWhere = false
    var cond = emptyNode()
}

class CreateIndex(val table: String, val col: String)

sealed interface Stmt {
    class SelectStmt(val s: Select) : Stmt
    class ExplainStmt(val s: Select) : Stmt
    class InsertStmt(val i: Insert) : Stmt
    class UpdateStmt(val u: Update) : Stmt
    class DeleteStmt(val d: Delete) : Stmt
    class IndexStmt(val c: CreateIndex) : Stmt
    data object NoStmt : Stmt
}
