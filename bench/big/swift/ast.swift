// Syntax tree of the statements.

// operators of unary and binary nodes
enum Op: Int {
    case add = 1, sub, mul, div, mod, eq, ne, lt, le, gt, ge, and, or, contains, starts, neg, not
}

// aggregate functions
enum AggFunc {
    case count, sum, min, max, avg
}

indirect enum Expr {
    case num(Int)
    case str(String)
    case col(String, String) // table ("" when not given), column
    case unary(Op, Node)
    case binary(Op, Node, Node)
    case agg(AggFunc, Node)
    case countStar
}

// An expression with the byte range of its source text.
struct Node {
    var e: Expr
    var start: Int
    var end: Int

    // a placeholder for missing parts
    static let empty = Node(e: .num(0), start: 0, end: 0)
}

struct Item {
    var expr: Node
    var alias: String // "" when there is none
    var text: String  // source text of the item, without the alias
}

struct Join {
    var table: String
    var cond: Node // .binary(.eq, col, col)
}

struct OrderItem {
    var name = ""     // output column name, or "" when given by position
    var position = 0
    var desc = false
}

struct Select {
    var star = false
    var items: [Item] = []
    var table = ""
    var joins: [Join] = []
    var hasWhere = false
    var cond = Node.empty
    var group: [Node] = [] // col nodes
    var order: [OrderItem] = []
    var hasLimit = false
    var limit = 0
}

struct Assign {
    var col: String
    var expr: Node
}

struct Insert {
    var table: String
    var values: [Node] // num or str
}

struct Update {
    var table: String
    var sets: [Assign]
    var hasWhere = false
    var cond = Node.empty
}

struct Delete {
    var table: String
    var hasWhere = false
    var cond = Node.empty
}

struct CreateIndex {
    var table: String
    var col: String
}

enum Stmt {
    case select(Select)
    case explain(Select)
    case insert(Insert)
    case update(Update)
    case delete(Delete)
    case index(CreateIndex)
    case none
}
