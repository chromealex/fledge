// Syntax tree of the statements.

// operators of Unary and Binary nodes
pub const OP_ADD: i32 = 1;
pub const OP_SUB: i32 = 2;
pub const OP_MUL: i32 = 3;
pub const OP_DIV: i32 = 4;
pub const OP_MOD: i32 = 5;
pub const OP_EQ: i32 = 6;
pub const OP_NE: i32 = 7;
pub const OP_LT: i32 = 8;
pub const OP_LE: i32 = 9;
pub const OP_GT: i32 = 10;
pub const OP_GE: i32 = 11;
pub const OP_AND: i32 = 12;
pub const OP_OR: i32 = 13;
pub const OP_CONTAINS: i32 = 14;
pub const OP_STARTS: i32 = 15;
pub const OP_NEG: i32 = 16;
pub const OP_NOT: i32 = 17;

// aggregate functions
pub const AGG_COUNT: i32 = 1;
pub const AGG_SUM: i32 = 2;
pub const AGG_MIN: i32 = 3;
pub const AGG_MAX: i32 = 4;
pub const AGG_AVG: i32 = 5;

#[derive(Clone)]
pub enum Expr {
    Num(i64),
    Str(String),
    Col(String, String), // table ("" when not given), column
    Unary(i32, Box<Node>),
    Binary(i32, Box<Node>, Box<Node>),
    Agg(i32, Box<Node>),
    CountStar,
}

// An expression with the byte range of its source text.
#[derive(Clone)]
pub struct Node {
    pub e: Expr,
    pub start: usize,
    pub end: usize,
}

pub struct Item {
    pub expr: Node,
    pub alias: String, // "" when there is none
    pub text: String,  // source text of the item, without the alias
}

pub struct Join {
    pub table: String,
    pub cond: Node, // Binary(OP_EQ, Col, Col)
}

pub struct OrderItem {
    pub name: String, // output column name, or "" when given by position
    pub position: i64,
    pub desc: bool,
}

pub struct Select {
    pub star: bool,
    pub items: Vec<Item>,
    pub table: String,
    pub joins: Vec<Join>,
    pub has_where: bool,
    pub cond: Node,
    pub group: Vec<Node>, // Col nodes
    pub order: Vec<OrderItem>,
    pub has_limit: bool,
    pub limit: i64,
}

pub struct Assign {
    pub col: String,
    pub expr: Node,
}

pub struct Insert {
    pub table: String,
    pub values: Vec<Node>, // Num or Str
}

pub struct Update {
    pub table: String,
    pub sets: Vec<Assign>,
    pub has_where: bool,
    pub cond: Node,
}

pub struct Delete {
    pub table: String,
    pub has_where: bool,
    pub cond: Node,
}

pub struct CreateIndex {
    pub table: String,
    pub col: String,
}

pub enum Stmt {
    SelectStmt(Select),
    ExplainStmt(Select),
    InsertStmt(Insert),
    UpdateStmt(Update),
    DeleteStmt(Delete),
    IndexStmt(CreateIndex),
    NoStmt,
}

pub fn node(e: Expr, start: usize, end: usize) -> Node {
    Node { e, start, end }
}

// a placeholder for missing parts
pub fn empty_node() -> Node {
    Node { e: Expr::Num(0), start: 0, end: 0 }
}

pub fn new_select() -> Select {
    Select { star: false, items: Vec::new(), table: String::new(), joins: Vec::new(), has_where: false,
        cond: empty_node(), group: Vec::new(), order: Vec::new(), has_limit: false, limit: 0 }
}

#[cfg(test)]
pub fn op_name(op: i32) -> &'static str {
    match op {
        OP_ADD => "+",
        OP_SUB => "-",
        OP_MUL => "*",
        OP_DIV => "/",
        OP_MOD => "%",
        OP_EQ => "=",
        OP_NE => "!=",
        OP_LT => "<",
        OP_LE => "<=",
        OP_GT => ">",
        OP_GE => ">=",
        OP_AND => "AND",
        OP_OR => "OR",
        OP_CONTAINS => "CONTAINS",
        OP_STARTS => "STARTS",
        OP_NEG => "-",
        OP_NOT => "NOT",
        _ => "?",
    }
}

#[cfg(test)]
pub fn agg_name(f: i32) -> &'static str {
    match f {
        AGG_COUNT => "COUNT",
        AGG_SUM => "SUM",
        AGG_MIN => "MIN",
        AGG_MAX => "MAX",
        _ => "AVG",
    }
}

// The tree as text with full parentheses, for tests.
#[cfg(test)]
pub fn show(n: &Node) -> String {
    match &n.e {
        Expr::Num(v) => v.to_string(),
        Expr::Str(s) => format!("'{}'", s),
        Expr::Col(t, c) => {
            if t.is_empty() {
                return c.clone();
            }
            format!("{}.{}", t, c)
        }
        Expr::Unary(op, a) => format!("({} {})", op_name(*op), show(a)),
        Expr::Binary(op, a, b) => format!("({} {} {})", show(a), op_name(*op), show(b)),
        Expr::Agg(f, a) => format!("{}({})", agg_name(*f), show(a)),
        Expr::CountStar => "COUNT(*)".to_string(),
    }
}
