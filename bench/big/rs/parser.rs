// Recursive descent parser: statement text to syntax tree.
// After the first error the parser sees only the end token, so every loop stops quickly.
use crate::ast::{self, Expr, Node, Stmt};
use crate::lexer::{self, Tok, Token};

struct Parser<'a> {
    src: &'a str,
    toks: Vec<Token>,
    pos: usize,
    err: String,
}

pub struct Parsed {
    pub stmt: Stmt,
    pub err: String, // "" when the statement is valid
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        if !self.err.is_empty() {
            return &self.toks[self.toks.len() - 1];
        }
        &self.toks[self.pos]
    }

    // records "unexpected TOKEN at N" for the current token, unless there is an error already
    fn fail(&mut self) {
        if self.err.is_empty() {
            let t = &self.toks[self.pos];
            self.err = format!("unexpected {} at {}", t.text, t.pos);
        }
    }

    fn advance(&mut self) {
        let kind = self.peek().kind;
        if self.err.is_empty() && kind != Tok::End {
            self.pos += 1;
        }
    }

    // end of the last token taken
    fn last_end(&self) -> usize {
        if self.pos == 0 {
            return 0;
        }
        self.toks[self.pos - 1].end
    }

    fn is_kw(&self, w: &str) -> bool {
        let t = self.peek();
        t.kind == Tok::Keyword && t.word == w
    }

    fn is_sym(&self, s: &str) -> bool {
        let t = self.peek();
        t.kind == Tok::Sym && t.text == s
    }

    fn accept_kw(&mut self, w: &str) -> bool {
        if self.is_kw(w) {
            self.advance();
            return true;
        }
        false
    }

    fn accept_sym(&mut self, s: &str) -> bool {
        if self.is_sym(s) {
            self.advance();
            return true;
        }
        false
    }

    fn expect_kw(&mut self, w: &str) {
        if !self.accept_kw(w) {
            self.fail();
        }
    }

    fn expect_sym(&mut self, s: &str) {
        if !self.accept_sym(s) {
            self.fail();
        }
    }

    fn expect_ident(&mut self) -> String {
        let t = self.peek();
        if t.kind == Tok::Ident {
            let text = t.text.clone();
            self.advance();
            return text;
        }
        self.fail();
        String::new()
    }

    fn expect_int(&mut self) -> i64 {
        let t = self.peek();
        if t.kind == Tok::Num {
            let num = t.num;
            self.advance();
            return num;
        }
        self.fail();
        0
    }

    // ---- expressions ----

    // expr := and {OR and}
    fn expr(&mut self) -> Node {
        let mut left = self.and();
        while self.accept_kw("OR") {
            let right = self.and();
            let (start, end) = (left.start, right.end);
            left = ast::node(Expr::Binary(ast::OP_OR, Box::new(left), Box::new(right)), start, end);
        }
        left
    }

    // and := not {AND not}
    fn and(&mut self) -> Node {
        let mut left = self.not();
        while self.accept_kw("AND") {
            let right = self.not();
            let (start, end) = (left.start, right.end);
            left = ast::node(Expr::Binary(ast::OP_AND, Box::new(left), Box::new(right)), start, end);
        }
        left
    }

    // not := NOT not | cmp
    fn not(&mut self) -> Node {
        let start = self.peek().pos;
        if self.accept_kw("NOT") {
            let inner = self.not();
            let end = inner.end;
            return ast::node(Expr::Unary(ast::OP_NOT, Box::new(inner)), start, end);
        }
        self.cmp()
    }

    // the comparison operator at the current token, or 0
    fn cmp_op(&self) -> i32 {
        let t = self.peek();
        if t.kind == Tok::Keyword {
            if t.word == "CONTAINS" {
                return ast::OP_CONTAINS;
            }
            if t.word == "STARTS" {
                return ast::OP_STARTS;
            }
            return 0;
        }
        if t.kind != Tok::Sym {
            return 0;
        }
        match t.text.as_str() {
            "=" => ast::OP_EQ,
            "!=" => ast::OP_NE,
            "<" => ast::OP_LT,
            "<=" => ast::OP_LE,
            ">" => ast::OP_GT,
            ">=" => ast::OP_GE,
            _ => 0,
        }
    }

    // cmp := sum [op sum]
    fn cmp(&mut self) -> Node {
        let left = self.sum();
        let op = self.cmp_op();
        if op == 0 {
            return left;
        }
        self.advance();
        let right = self.sum();
        let (start, end) = (left.start, right.end);
        ast::node(Expr::Binary(op, Box::new(left), Box::new(right)), start, end)
    }

    // sum := prod {(+|-) prod}
    fn sum(&mut self) -> Node {
        let mut left = self.prod();
        loop {
            let op = if self.is_sym("+") {
                ast::OP_ADD
            } else if self.is_sym("-") {
                ast::OP_SUB
            } else {
                break;
            };
            self.advance();
            let right = self.prod();
            let (start, end) = (left.start, right.end);
            left = ast::node(Expr::Binary(op, Box::new(left), Box::new(right)), start, end);
        }
        left
    }

    // prod := unary {(*|/|%) unary}
    fn prod(&mut self) -> Node {
        let mut left = self.unary();
        loop {
            let op = if self.is_sym("*") {
                ast::OP_MUL
            } else if self.is_sym("/") {
                ast::OP_DIV
            } else if self.is_sym("%") {
                ast::OP_MOD
            } else {
                break;
            };
            self.advance();
            let right = self.unary();
            let (start, end) = (left.start, right.end);
            left = ast::node(Expr::Binary(op, Box::new(left), Box::new(right)), start, end);
        }
        left
    }

    // unary := - unary | atom
    fn unary(&mut self) -> Node {
        let start = self.peek().pos;
        if self.accept_sym("-") {
            let inner = self.unary();
            let end = inner.end;
            return ast::node(Expr::Unary(ast::OP_NEG, Box::new(inner)), start, end);
        }
        self.atom()
    }

    // colref := ident [. ident]
    fn colref(&mut self) -> Node {
        let start = self.peek().pos;
        let first = self.expect_ident();
        if self.accept_sym(".") {
            let second = self.expect_ident();
            return ast::node(Expr::Col(first, second), start, self.last_end());
        }
        ast::node(Expr::Col(String::new(), first), start, self.last_end())
    }

    // atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
    fn atom(&mut self) -> Node {
        let t = self.peek().clone();
        if t.kind == Tok::Num {
            self.advance();
            return ast::node(Expr::Num(t.num), t.pos, t.end);
        }
        if t.kind == Tok::Str {
            self.advance();
            return ast::node(Expr::Str(t.word), t.pos, t.end);
        }
        if t.kind == Tok::Ident {
            return self.colref();
        }
        if t.kind == Tok::Keyword && agg_func(&t.word) != 0 {
            let f = agg_func(&t.word);
            self.advance();
            self.expect_sym("(");
            if f == ast::AGG_COUNT && self.accept_sym("*") {
                self.expect_sym(")");
                return ast::node(Expr::CountStar, t.pos, self.last_end());
            }
            let arg = self.expr();
            self.expect_sym(")");
            return ast::node(Expr::Agg(f, Box::new(arg)), t.pos, self.last_end());
        }
        if self.accept_sym("(") {
            let inner = self.expr();
            self.expect_sym(")");
            return ast::node(inner.e, t.pos, self.last_end());
        }
        self.fail();
        ast::empty_node()
    }

    // ---- statements ----

    fn item(&mut self) -> ast::Item {
        let start = self.peek().pos;
        let e = self.expr();
        let text = self.src[start..start.max(self.last_end())].to_string();
        let mut alias = String::new();
        if self.accept_kw("AS") {
            alias = self.expect_ident();
        }
        ast::Item { expr: e, alias, text }
    }

    // oitem := (ident | ident.ident | int) [ASC | DESC]
    fn order_item(&mut self) -> ast::OrderItem {
        let mut o = ast::OrderItem { name: String::new(), position: 0, desc: false };
        if self.peek().kind == Tok::Num {
            o.position = self.expect_int();
        } else {
            o.name = self.expect_ident();
            if self.accept_sym(".") {
                o.name = o.name + "." + &self.expect_ident();
            }
        }
        if self.accept_kw("DESC") {
            o.desc = true;
        } else {
            self.accept_kw("ASC");
        }
        o
    }

    fn select(&mut self) -> ast::Select {
        let mut s = ast::new_select();
        self.expect_kw("SELECT");
        if self.accept_sym("*") {
            s.star = true;
        } else {
            s.items.push(self.item());
            while self.accept_sym(",") {
                s.items.push(self.item());
            }
        }
        self.expect_kw("FROM");
        s.table = self.expect_ident();
        while self.accept_kw("JOIN") {
            let name = self.expect_ident();
            self.expect_kw("ON");
            let left = self.colref();
            self.expect_sym("=");
            let right = self.colref();
            let (start, end) = (left.start, right.end);
            let cond = ast::node(Expr::Binary(ast::OP_EQ, Box::new(left), Box::new(right)), start, end);
            s.joins.push(ast::Join { table: name, cond });
        }
        if self.accept_kw("WHERE") {
            s.has_where = true;
            s.cond = self.expr();
        }
        if self.accept_kw("GROUP") {
            self.expect_kw("BY");
            s.group.push(self.colref());
            while self.accept_sym(",") {
                s.group.push(self.colref());
            }
        }
        if self.accept_kw("ORDER") {
            self.expect_kw("BY");
            s.order.push(self.order_item());
            while self.accept_sym(",") {
                s.order.push(self.order_item());
            }
        }
        if self.accept_kw("LIMIT") {
            s.has_limit = true;
            s.limit = self.expect_int();
        }
        s
    }

    // literal := int | -int | 'text'
    fn literal(&mut self) -> Node {
        let t = self.peek().clone();
        if t.kind == Tok::Str {
            self.advance();
            return ast::node(Expr::Str(t.word), t.pos, t.end);
        }
        let neg = self.accept_sym("-");
        let v = self.expect_int();
        if neg {
            return ast::node(Expr::Num(-v), t.pos, self.last_end());
        }
        ast::node(Expr::Num(v), t.pos, self.last_end())
    }

    fn insert(&mut self) -> ast::Insert {
        self.expect_kw("INSERT");
        self.expect_kw("INTO");
        let name = self.expect_ident();
        self.expect_kw("VALUES");
        self.expect_sym("(");
        let mut values = vec![self.literal()];
        while self.accept_sym(",") {
            values.push(self.literal());
        }
        self.expect_sym(")");
        ast::Insert { table: name, values }
    }

    fn assign(&mut self) -> ast::Assign {
        let col = self.expect_ident();
        self.expect_sym("=");
        ast::Assign { col, expr: self.expr() }
    }

    fn update(&mut self) -> ast::Update {
        self.expect_kw("UPDATE");
        let name = self.expect_ident();
        self.expect_kw("SET");
        let mut sets = vec![self.assign()];
        while self.accept_sym(",") {
            sets.push(self.assign());
        }
        let mut u = ast::Update { table: name, sets, has_where: false, cond: ast::empty_node() };
        if self.accept_kw("WHERE") {
            u.has_where = true;
            u.cond = self.expr();
        }
        u
    }

    fn delete(&mut self) -> ast::Delete {
        self.expect_kw("DELETE");
        self.expect_kw("FROM");
        let name = self.expect_ident();
        let mut d = ast::Delete { table: name, has_where: false, cond: ast::empty_node() };
        if self.accept_kw("WHERE") {
            d.has_where = true;
            d.cond = self.expr();
        }
        d
    }

    fn create_index(&mut self) -> ast::CreateIndex {
        self.expect_kw("CREATE");
        self.expect_kw("INDEX");
        self.expect_kw("ON");
        let name = self.expect_ident();
        self.expect_sym("(");
        let col = self.expect_ident();
        self.expect_sym(")");
        ast::CreateIndex { table: name, col }
    }
}

fn agg_func(w: &str) -> i32 {
    match w {
        "COUNT" => ast::AGG_COUNT,
        "SUM" => ast::AGG_SUM,
        "MIN" => ast::AGG_MIN,
        "MAX" => ast::AGG_MAX,
        "AVG" => ast::AGG_AVG,
        _ => 0,
    }
}

// Parses one statement. An optional ";" may end it; nothing may follow.
pub fn parse(src: &str) -> Parsed {
    let mut p = Parser { src, toks: lexer::tokenize(src), pos: 0, err: String::new() };
    let mut stmt = Stmt::NoStmt;
    if p.is_kw("SELECT") {
        stmt = Stmt::SelectStmt(p.select());
    } else if p.accept_kw("EXPLAIN") {
        stmt = Stmt::ExplainStmt(p.select());
    } else if p.is_kw("INSERT") {
        stmt = Stmt::InsertStmt(p.insert());
    } else if p.is_kw("UPDATE") {
        stmt = Stmt::UpdateStmt(p.update());
    } else if p.is_kw("DELETE") {
        stmt = Stmt::DeleteStmt(p.delete());
    } else if p.is_kw("CREATE") {
        stmt = Stmt::IndexStmt(p.create_index());
    } else {
        p.fail();
    }
    p.accept_sym(";");
    if p.peek().kind != Tok::End {
        p.fail();
    }
    Parsed { stmt, err: p.err }
}

#[cfg(test)]
mod tests {
    use super::*;

    // the WHERE of a SELECT as a fully parenthesised text, or the error
    fn where_of(src: &str) -> String {
        let r = parse(src);
        if !r.err.is_empty() {
            return r.err;
        }
        match r.stmt {
            Stmt::SelectStmt(s) => ast::show(&s.cond),
            _ => "?".to_string(),
        }
    }

    #[test]
    fn precedence() {
        assert_eq!(where_of("SELECT a FROM t WHERE a + 2 * b > 3 AND NOT c OR d = 'x'"),
            "((((a + (2 * b)) > 3) AND (NOT c)) OR (d = 'x'))");
        assert_eq!(where_of("select a from t where a+2*b>3"), "((a + (2 * b)) > 3)");
        assert_eq!(where_of("select a from t where - a - -b % 4"), "((- a) - ((- b) % 4))");
        assert_eq!(where_of("select a from t where not a and b or c"), "(((NOT a) AND b) OR c)");
        assert_eq!(where_of("select a from t where name contains 'ka' and t.x starts 'K'"),
            "((name CONTAINS 'ka') AND (t.x STARTS 'K'))");
        assert_eq!(where_of("select a from t where SUM(x) * 2 = (y)"), "((SUM(x) * 2) = y)");
    }

    #[test]
    fn syntax_errors() {
        assert_eq!(where_of("SELECT a FROM t WHERE"), "unexpected end at 21");
        assert_eq!(where_of("SELECT a, FROM t"), "unexpected FROM at 10");
        assert_eq!(where_of("SELECT a FROM t LIMIT 3 4"), "unexpected 4 at 24");
        assert_eq!(where_of("SELECT a FROM t WHERE a < > 3"), "unexpected > at 26");
        assert_eq!(where_of("SELECT a FROM t WHERE x ! 3"), "unexpected ! at 24");
        assert_eq!(parse("DROP TABLE t").err, "unexpected DROP at 0");
        assert_eq!(parse("drop table t").err, "unexpected drop at 0");
        assert_eq!(parse("SELECT * FROM t;").err, "");
    }

    #[test]
    fn items_and_statements() {
        let r = parse("SELECT  price * 2  AS dbl, COUNT(*) FROM products GROUP BY category ORDER BY 2 DESC, dbl LIMIT 5");
        assert_eq!(r.err, "");
        match r.stmt {
            Stmt::SelectStmt(s) => {
                assert_eq!(s.items.len(), 2);
                assert!(s.items[0].text == "price * 2" && s.items[0].alias == "dbl");
                assert_eq!(s.items[1].text, "COUNT(*)");
                assert!(s.group.len() == 1 && s.order[0].position == 2 && s.order[0].desc);
                assert!(s.order[1].name == "dbl" && !s.order[1].desc);
                assert!(s.has_limit && s.limit == 5);
            }
            _ => panic!(),
        }
        assert_eq!(parse("INSERT INTO cities VALUES (41, 'Nowhere', 'north', -5)").err, "");
        assert_eq!(parse("UPDATE orders SET qty = qty + 1, day = 0 WHERE id = 3").err, "");
        assert_eq!(parse("CREATE INDEX ON orders (day)").err, "");
        assert_eq!(parse("CREATE INDEX ON orders day").err, "unexpected day at 23");
    }
}
