// Binds names of a statement to tables and columns, checks types and picks the access path.
use crate::ast::{self, Expr, Node};
use crate::table::{self, Db, Table};

// An expression with columns resolved and types checked.
#[derive(Clone)]
pub enum Code {
    IntLit(i64),
    TextLit(String),
    IntCol(usize, usize), // slot of the table in the query, column
    TextCol(usize, usize),
    AggVal(usize), // value of the aggregate with this number in the current group
    Neg(Box<Code>),
    Not(Box<Code>),
    And(Box<Code>, Box<Code>),
    Or(Box<Code>, Box<Code>),
    Arith(i32, Box<Code>, Box<Code>),   // ast::OP_ADD .. ast::OP_MOD
    CmpInt(i32, Box<Code>, Box<Code>),  // ast::OP_EQ .. ast::OP_GE
    CmpText(i32, Box<Code>, Box<Code>),
    Contains(Box<Code>, Box<Code>),
    Starts(Box<Code>, Box<Code>),
}

pub struct Bound {
    pub code: Code,
    pub is_text: bool,
}

pub struct AggSpec {
    pub func: i32, // ast::AGG_*
    pub arg: Code, // not used by COUNT
}

// where the rows of the first table come from
pub struct Access {
    pub use_index: bool,
    pub index: usize, // position in the table's indexes
    pub col: usize,
    pub is_text: bool,
    pub key_int: i64,
    pub key_text: String,
}

pub struct JoinPlan {
    pub slot: usize,          // slot of the joined table
    pub col: usize,           // its ON column
    pub other_slot: usize,    // the earlier table of the ON condition
    pub other_col: usize,
    pub is_text: bool,
    pub index: Option<usize>, // index of the joined table on col, or None for a temporary hash table
}

pub struct OutCol {
    pub name: String,
    pub code: Code,
    pub is_text: bool,
}

pub struct SortKey {
    pub col: usize, // output column
    pub desc: bool,
}

pub struct Query {
    pub err: String,
    pub tables: Vec<usize>, // positions in the database: FROM table, then the joined ones (the slots)
    pub names: Vec<String>,
    pub access: Access,
    pub joins: Vec<JoinPlan>,
    pub has_filter: bool,
    pub filter: Code,
    pub group: Vec<Code>,
    pub group_text: Vec<bool>,
    pub grouped: bool, // GROUP BY or aggregates: output rows are groups
    pub aggs: Vec<AggSpec>,
    pub outs: Vec<OutCol>,    // output columns; for UPDATE the new values
    pub set_cols: Vec<usize>, // UPDATE: the column each of outs goes to
    pub keys: Vec<SortKey>,
    pub has_limit: bool,
    pub limit: i64,
}

struct Binder<'a> {
    src: &'a str,
    db: &'a Db,
    tables: Vec<usize>,
    names: Vec<String>,
    visible: usize, // only the first slots can be named (ON conditions)
    aggs_ok: bool,
    in_agg: bool,
    aggs: Vec<AggSpec>,
    err: String,
}

#[derive(Clone, Copy)]
struct ColPos {
    slot: usize,
    col: usize,
    is_text: bool,
}

fn new_query() -> Query {
    let access = Access { use_index: false, index: 0, col: 0, is_text: false, key_int: 0, key_text: String::new() };
    Query { err: String::new(), tables: Vec::new(), names: Vec::new(), access, joins: Vec::new(),
        has_filter: false, filter: Code::IntLit(1), group: Vec::new(), group_text: Vec::new(), grouped: false,
        aggs: Vec::new(), outs: Vec::new(), set_cols: Vec::new(), keys: Vec::new(), has_limit: false, limit: 0 }
}

fn new_binder<'a>(src: &'a str, db: &'a Db, q: &Query) -> Binder<'a> {
    Binder { src, db, tables: q.tables.clone(), names: q.names.clone(), visible: q.tables.len(),
        aggs_ok: false, in_agg: false, aggs: Vec::new(), err: String::new() }
}

fn bad() -> Bound {
    Bound { code: Code::IntLit(0), is_text: false }
}

fn col_name(qual: &str, col: &str) -> String {
    if qual.is_empty() {
        return col.to_string();
    }
    format!("{}.{}", qual, col)
}

fn col_code(p: ColPos) -> Code {
    if p.is_text {
        return Code::TextCol(p.slot, p.col);
    }
    Code::IntCol(p.slot, p.col)
}

impl<'a> Binder<'a> {
    fn table(&self, slot: usize) -> &'a Table {
        &self.db.tables[self.tables[slot]]
    }

    fn fail(&mut self, msg: String) {
        if self.err.is_empty() {
            self.err = msg;
        }
    }

    fn text_of(&self, n: &Node) -> &'a str {
        &self.src[n.start..n.end]
    }

    fn mismatch(&mut self, n: &Node) {
        let msg = format!("type mismatch in {}", self.text_of(n));
        self.fail(msg);
    }

    // Finds a column: table.col, or col alone if exactly one visible table has it.
    fn resolve(&mut self, qual: &str, col: &str) -> Option<ColPos> {
        if !qual.is_empty() {
            for s in 0..self.visible {
                if self.names[s] == qual {
                    let t = self.table(s);
                    match table::col_index(t, col) {
                        None => break,
                        Some(ci) => return Some(ColPos { slot: s, col: ci, is_text: t.cols[ci].is_text }),
                    }
                }
            }
            self.fail(format!("unknown column {}", col_name(qual, col)));
            return None;
        }
        let mut found: Option<(usize, usize)> = None;
        let mut count = 0;
        for s in 0..self.visible {
            if let Some(ci) = table::col_index(self.table(s), col) {
                count += 1;
                if found.is_none() {
                    found = Some((s, ci));
                }
            }
        }
        if count == 0 {
            self.fail(format!("unknown column {}", col));
            return None;
        }
        if count > 1 {
            self.fail(format!("ambiguous column {}", col));
            return None;
        }
        let (s, ci) = found.unwrap();
        Some(ColPos { slot: s, col: ci, is_text: self.table(s).cols[ci].is_text })
    }

    fn aggregate(&mut self, n: &Node, func: i32, arg: Option<&Node>) -> Bound {
        if !self.aggs_ok || self.in_agg {
            self.fail("aggregate not allowed here".to_string());
            return bad();
        }
        let mut code = Code::IntLit(0);
        if let Some(arg) = arg {
            self.in_agg = true;
            let x = self.bind(arg);
            self.in_agg = false;
            if !self.err.is_empty() {
                return bad();
            }
            if x.is_text && func != ast::AGG_COUNT {
                self.mismatch(n);
                return bad();
            }
            code = x.code;
        }
        self.aggs.push(AggSpec { func, arg: code });
        Bound { code: Code::AggVal(self.aggs.len() - 1), is_text: false }
    }

    fn binary(&mut self, n: &Node, op: i32, l: Bound, r: Bound) -> Bound {
        let (lc, rc) = (Box::new(l.code), Box::new(r.code));
        if op == ast::OP_CONTAINS || op == ast::OP_STARTS {
            if !l.is_text || !r.is_text {
                self.mismatch(n);
                return bad();
            }
            if op == ast::OP_CONTAINS {
                return Bound { code: Code::Contains(lc, rc), is_text: false };
            }
            return Bound { code: Code::Starts(lc, rc), is_text: false };
        }
        if (ast::OP_EQ..=ast::OP_GE).contains(&op) {
            if l.is_text != r.is_text {
                self.mismatch(n);
                return bad();
            }
            if l.is_text {
                return Bound { code: Code::CmpText(op, lc, rc), is_text: false };
            }
            return Bound { code: Code::CmpInt(op, lc, rc), is_text: false };
        }
        // arithmetic, AND, OR: integers only
        if l.is_text || r.is_text {
            self.mismatch(n);
            return bad();
        }
        if op == ast::OP_AND {
            return Bound { code: Code::And(lc, rc), is_text: false };
        }
        if op == ast::OP_OR {
            return Bound { code: Code::Or(lc, rc), is_text: false };
        }
        Bound { code: Code::Arith(op, lc, rc), is_text: false }
    }

    // Binds an expression; on an error self.err is set and the result is a placeholder.
    fn bind(&mut self, n: &Node) -> Bound {
        if !self.err.is_empty() {
            return bad();
        }
        match &n.e {
            Expr::Num(v) => Bound { code: Code::IntLit(*v), is_text: false },
            Expr::Str(s) => Bound { code: Code::TextLit(s.clone()), is_text: true },
            Expr::Col(t, c) => match self.resolve(t, c) {
                None => bad(),
                Some(p) => Bound { code: col_code(p), is_text: p.is_text },
            },
            Expr::Unary(op, a) => {
                let x = self.bind(a);
                if !self.err.is_empty() {
                    return bad();
                }
                if x.is_text {
                    self.mismatch(n);
                    return bad();
                }
                if *op == ast::OP_NEG {
                    return Bound { code: Code::Neg(Box::new(x.code)), is_text: false };
                }
                Bound { code: Code::Not(Box::new(x.code)), is_text: false }
            }
            Expr::Binary(op, a, c) => {
                let l = self.bind(a);
                let r = self.bind(c);
                if !self.err.is_empty() {
                    return bad();
                }
                self.binary(n, *op, l, r)
            }
            Expr::Agg(f, a) => self.aggregate(n, *f, Some(a)),
            Expr::CountStar => self.aggregate(n, ast::AGG_COUNT, None),
        }
    }

    // Binds a WHERE condition, which must be an integer.
    fn bind_cond(&mut self, n: &Node) -> Code {
        self.aggs_ok = false;
        let x = self.bind(n);
        if self.err.is_empty() && x.is_text {
            self.mismatch(n);
        }
        x.code
    }
}

fn add_table(q: &mut Query, db: &Db, name: &str) -> bool {
    match table::find_table(db, name) {
        None => {
            q.err = format!("unknown table {}", name);
            false
        }
        Some(at) => {
            q.tables.push(at);
            q.names.push(name.to_string());
            true
        }
    }
}

// ---- access path ----

// the conjuncts of a chain of AND, in source order
fn conjuncts<'n>(n: &'n Node, out: &mut Vec<&'n Node>) {
    if let Expr::Binary(op, a, c) = &n.e {
        if *op == ast::OP_AND {
            conjuncts(a, out);
            conjuncts(c, out);
            return;
        }
    }
    out.push(n);
}

// Uses an index for "col = literal" when col is an indexed column of the first table.
fn try_index(b: &mut Binder, q: &mut Query, col: &Node, lit: &Node) -> bool {
    let (qual, name) = match &col.e {
        Expr::Col(t, c) => (t, c),
        _ => return false,
    };
    let mut key_int: i64 = 0;
    let mut key_text = String::new();
    match &lit.e {
        Expr::Num(v) => key_int = *v,
        Expr::Str(s) => key_text = s.clone(),
        _ => return false,
    }
    let p = match b.resolve(qual, name) {
        Some(p) if p.slot == 0 => p,
        _ => return false,
    };
    let at = match table::find_index(b.table(0), p.col) {
        Some(at) => at,
        None => return false,
    };
    q.access = Access { use_index: true, index: at, col: p.col, is_text: p.is_text, key_int, key_text };
    true
}

fn choose_access(b: &mut Binder, q: &mut Query, has_where: bool, cond: &Node) {
    if !has_where {
        return;
    }
    let mut parts: Vec<&Node> = Vec::new();
    conjuncts(cond, &mut parts);
    for n in parts {
        if let Expr::Binary(op, a, c) = &n.e {
            if *op == ast::OP_EQ && (try_index(b, q, a, c) || try_index(b, q, c, a)) {
                return;
            }
        }
    }
}

// ---- statements ----

fn plan_join(b: &mut Binder, q: &mut Query, k: usize, j: &ast::Join) {
    let slot = k + 1;
    b.visible = slot + 1;
    b.aggs_ok = false;
    let (mut lq, mut lc, mut rq, mut rc) = ("", "", "", "");
    let mut right_text = "";
    if let Expr::Binary(_, l, r) = &j.cond.e {
        if let Expr::Col(t, c) = &l.e {
            lq = t;
            lc = c;
        }
        if let Expr::Col(t, c) = &r.e {
            rq = t;
            rc = c;
        }
        right_text = b.text_of(r);
    }
    let lp = match b.resolve(lq, lc) {
        Some(p) => p,
        None => return,
    };
    let rp = match b.resolve(rq, rc) {
        Some(p) => p,
        None => return,
    };
    let mut mine = lp;
    let mut other = rp;
    if rp.slot == slot && lp.slot < slot {
        mine = rp;
        other = lp;
    } else if !(lp.slot == slot && rp.slot < slot) {
        b.fail(format!("unknown column {}", right_text));
        return;
    }
    if mine.is_text != other.is_text {
        b.mismatch(&j.cond);
        return;
    }
    let index = table::find_index(b.table(slot), mine.col);
    q.joins.push(JoinPlan { slot, col: mine.col, other_slot: other.slot, other_col: other.col,
        is_text: mine.is_text, index });
}

fn plan_order(q: &mut Query, s: &ast::Select) {
    for o in &s.order {
        let col = if o.name.is_empty() {
            if o.position >= 1 && o.position <= q.outs.len() as i64 {
                Some(o.position as usize - 1)
            } else {
                None
            }
        } else {
            q.outs.iter().position(|out| out.name == o.name)
        };
        let col = match col {
            Some(c) => c,
            None => {
                if o.name.is_empty() {
                    q.err = format!("unknown column {}", o.position);
                } else {
                    q.err = format!("unknown column {}", o.name);
                }
                return;
            }
        };
        q.keys.push(SortKey { col, desc: o.desc });
    }
}

// Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
pub fn plan_select(db: &Db, s: &ast::Select, src: &str) -> Query {
    let mut q = new_query();
    if !add_table(&mut q, db, &s.table) {
        return q;
    }
    for j in &s.joins {
        if !add_table(&mut q, db, &j.table) {
            return q;
        }
    }
    let mut b = new_binder(src, db, &q);
    if s.star {
        for slot in 0..q.tables.len() {
            let t = &db.tables[q.tables[slot]];
            for (ci, c) in t.cols.iter().enumerate() {
                let p = ColPos { slot, col: ci, is_text: c.is_text };
                q.outs.push(OutCol { name: format!("{}.{}", t.name, c.name), code: col_code(p), is_text: p.is_text });
            }
        }
    } else {
        for it in &s.items {
            b.aggs_ok = true;
            let x = b.bind(&it.expr);
            let name = if it.alias.is_empty() { it.text.clone() } else { it.alias.clone() };
            q.outs.push(OutCol { name, code: x.code, is_text: x.is_text });
        }
    }
    for (k, j) in s.joins.iter().enumerate() {
        if b.err.is_empty() {
            plan_join(&mut b, &mut q, k, j);
        }
    }
    b.visible = q.tables.len();
    if s.has_where {
        q.has_filter = true;
        q.filter = b.bind_cond(&s.cond);
    }
    for g in &s.group {
        b.aggs_ok = false;
        let x = b.bind(g);
        q.group.push(x.code);
        q.group_text.push(x.is_text);
    }
    if !b.err.is_empty() {
        q.err = b.err;
        return q;
    }
    q.aggs = std::mem::take(&mut b.aggs);
    q.grouped = !q.group.is_empty() || !q.aggs.is_empty();
    plan_order(&mut q, s);
    if !q.err.is_empty() {
        return q;
    }
    q.has_limit = s.has_limit;
    q.limit = s.limit;
    choose_access(&mut b, &mut q, s.has_where, &s.cond);
    q
}

// Plans UPDATE: outs[i] is the new value of column set_cols[i].
pub fn plan_update(db: &Db, u: &ast::Update, src: &str) -> Query {
    let mut q = new_query();
    if !add_table(&mut q, db, &u.table) {
        return q;
    }
    let mut b = new_binder(src, db, &q);
    let t = &db.tables[q.tables[0]];
    for a in &u.sets {
        let ci = match table::col_index(t, &a.col) {
            Some(ci) => ci,
            None => {
                b.fail(format!("unknown column {}", a.col));
                break;
            }
        };
        b.aggs_ok = false;
        let x = b.bind(&a.expr);
        if b.err.is_empty() && x.is_text != t.cols[ci].is_text {
            b.mismatch(&a.expr);
        }
        q.outs.push(OutCol { name: a.col.clone(), code: x.code, is_text: x.is_text });
        q.set_cols.push(ci);
    }
    if u.has_where {
        q.has_filter = true;
        q.filter = b.bind_cond(&u.cond);
    }
    if !b.err.is_empty() {
        q.err = b.err;
        return q;
    }
    choose_access(&mut b, &mut q, u.has_where, &u.cond);
    q
}

pub fn plan_delete(db: &Db, d: &ast::Delete, src: &str) -> Query {
    let mut q = new_query();
    if !add_table(&mut q, db, &d.table) {
        return q;
    }
    let mut b = new_binder(src, db, &q);
    if d.has_where {
        q.has_filter = true;
        q.filter = b.bind_cond(&d.cond);
    }
    if !b.err.is_empty() {
        q.err = b.err;
        return q;
    }
    choose_access(&mut b, &mut q, d.has_where, &d.cond);
    q
}

// The lines EXPLAIN prints.
pub fn explain(db: &Db, q: &Query) -> Vec<String> {
    let mut lines = Vec::new();
    let t = &db.tables[q.tables[0]];
    if q.access.use_index {
        let value = if q.access.is_text {
            format!("'{}'", q.access.key_text)
        } else {
            q.access.key_int.to_string()
        };
        lines.push(format!("index {}.{} = {}", t.name, t.cols[q.access.col].name, value));
    } else {
        lines.push(format!("scan {}", t.name));
    }
    for j in &q.joins {
        let jt = &db.tables[q.tables[j.slot]];
        let how = if j.index.is_some() { "index" } else { "hash" };
        lines.push(format!("join {} by {} {}.{}", jt.name, how, jt.name, jt.cols[j.col].name));
    }
    if q.has_filter {
        lines.push("filter".to_string());
    }
    if !q.group.is_empty() {
        lines.push(format!("group by {} columns", q.group.len()));
    } else if !q.aggs.is_empty() {
        lines.push("aggregate".to_string());
    }
    if !q.keys.is_empty() {
        lines.push(format!("sort by {} keys", q.keys.len()));
    }
    if q.has_limit {
        lines.push(format!("limit {}", q.limit));
    }
    lines
}
