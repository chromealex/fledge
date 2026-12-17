// Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.
use std::cmp::Ordering;
use std::collections::HashMap;

use crate::ast::{self, Expr, Stmt};
use crate::parser;
use crate::plan::{self, Code, Query};
use crate::table::{self, Db, Table};

// The result of one statement.
pub struct Result {
    pub err: String,    // "" when the statement worked
    pub is_table: bool, // SELECT: names, columns and order are set; else lines
    pub lines: Vec<String>,
    pub names: Vec<String>,
    pub is_text: Vec<bool>,
    pub ints: Vec<Vec<i64>>,     // per output column, used for integer columns
    pub texts: Vec<Vec<String>>, // per output column, used for text columns
    pub order: Vec<usize>,       // the rows of the result, after ORDER BY and LIMIT
}

// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
struct Ctx<'a> {
    tables: Vec<&'a Table>,
    rows: &'a [usize],   // combinations, one row number per table, one after the other
    base: Option<usize>, // where the current combination starts in rows
    aggs: Vec<i64>,
    agg_base: usize,
}

fn new_result() -> Result {
    Result { err: String::new(), is_table: false, lines: Vec::new(), names: Vec::new(), is_text: Vec::new(),
        ints: Vec::new(), texts: Vec::new(), order: Vec::new() }
}

fn error(msg: String) -> Result {
    let mut r = new_result();
    r.err = msg;
    r
}

fn message(line: String) -> Result {
    let mut r = new_result();
    r.lines.push(line);
    r
}

pub fn row_count(r: &Result) -> usize {
    r.order.len()
}

// ---- expressions ----

fn flag(b: bool) -> i64 {
    if b {
        1
    } else {
        0
    }
}

fn arith(op: i32, a: i64, b: i64) -> i64 {
    match op {
        ast::OP_ADD => a + b,
        ast::OP_SUB => a - b,
        ast::OP_MUL => a * b,
        ast::OP_DIV => {
            if b == 0 {
                return 0;
            }
            a / b
        }
        _ => {
            if b == 0 {
                return 0;
            }
            a % b
        }
    }
}

fn test_cmp(op: i32, c: Ordering) -> i64 {
    match op {
        ast::OP_EQ => flag(c == Ordering::Equal),
        ast::OP_NE => flag(c != Ordering::Equal),
        ast::OP_LT => flag(c == Ordering::Less),
        ast::OP_LE => flag(c != Ordering::Greater),
        ast::OP_GT => flag(c == Ordering::Greater),
        _ => flag(c != Ordering::Less),
    }
}

fn eval_int(c: &Code, x: &Ctx) -> i64 {
    match c {
        Code::IntLit(v) => *v,
        Code::IntCol(slot, col) => match x.base {
            None => 0,
            Some(base) => x.tables[*slot].cols[*col].ints[x.rows[base + slot]],
        },
        Code::AggVal(i) => x.aggs[x.agg_base + i],
        Code::Neg(a) => -eval_int(a, x),
        Code::Not(a) => flag(eval_int(a, x) == 0),
        Code::And(a, b) => flag(eval_int(a, x) != 0 && eval_int(b, x) != 0),
        Code::Or(a, b) => flag(eval_int(a, x) != 0 || eval_int(b, x) != 0),
        Code::Arith(op, a, b) => arith(*op, eval_int(a, x), eval_int(b, x)),
        Code::CmpInt(op, a, b) => test_cmp(*op, eval_int(a, x).cmp(&eval_int(b, x))),
        Code::CmpText(op, a, b) => test_cmp(*op, eval_text(a, x).cmp(eval_text(b, x))),
        Code::Contains(a, b) => flag(eval_text(a, x).contains(eval_text(b, x))),
        Code::Starts(a, b) => flag(eval_text(a, x).starts_with(eval_text(b, x))),
        _ => 0,
    }
}

fn eval_text<'a>(c: &'a Code, x: &Ctx<'a>) -> &'a str {
    match c {
        Code::TextLit(s) => s,
        Code::TextCol(slot, col) => match x.base {
            None => "",
            Some(base) => &x.tables[*slot].cols[*col].texts[x.rows[base + slot]],
        },
        _ => "",
    }
}

// ---- rows ----

// rows of the first table: the rows of the chosen index key, or all live rows
fn candidates(db: &Db, q: &Query) -> Vec<usize> {
    let t = &db.tables[q.tables[0]];
    if !q.access.use_index {
        return table::live_rows(t);
    }
    let ix = &t.indexes[q.access.index];
    if q.access.is_text {
        return table::rows_of_text(ix, &q.access.key_text).to_vec();
    }
    table::rows_of_int(ix, q.access.key_int).to_vec()
}

fn new_ctx<'a>(db: &'a Db, q: &Query, rows: &'a [usize]) -> Ctx<'a> {
    let tables = q.tables.iter().map(|&at| &db.tables[at]).collect();
    Ctx { tables, rows, base: Some(0), aggs: Vec::new(), agg_base: 0 }
}

// Extends every combination of width w by the matching rows of the joined table.
fn join(db: &Db, q: &Query, rows: &[usize], w: usize, j: &plan::JoinPlan) -> Vec<usize> {
    let t = &db.tables[q.tables[j.slot]];
    // built even when the table has an index, as the Fledge version does
    let built = table::build_index(t, j.col);
    let ix = match j.index {
        Some(at) => &t.indexes[at],
        None => &built,
    };
    let other = &db.tables[q.tables[j.other_slot]].cols[j.other_col];
    let mut out = Vec::new();
    let n = rows.len() / w;
    for c in 0..n {
        let base = c * w;
        let row = rows[base + j.other_slot];
        let matches = if j.is_text {
            table::rows_of_text(ix, &other.texts[row])
        } else {
            table::rows_of_int(ix, other.ints[row])
        };
        for &m in matches {
            out.extend_from_slice(&rows[base..base + w]);
            out.push(m);
        }
    }
    out
}

// Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
fn matching_rows(db: &Db, q: &Query) -> Vec<usize> {
    let rows = candidates(db, q);
    if !q.has_filter {
        return rows;
    }
    let mut x = new_ctx(db, q, &rows);
    let mut out = Vec::new();
    for (i, &row) in rows.iter().enumerate() {
        x.base = Some(i);
        if eval_int(&q.filter, &x) != 0 {
            out.push(row);
        }
    }
    out
}

// ---- SELECT ----

fn add_columns(q: &Query, r: &mut Result) {
    r.is_table = true;
    for o in &q.outs {
        r.names.push(o.name.clone());
        r.is_text.push(o.is_text);
        r.ints.push(Vec::new());
        r.texts.push(Vec::new());
    }
}

fn emit_row(q: &Query, r: &mut Result, x: &Ctx) {
    for (i, o) in q.outs.iter().enumerate() {
        if o.is_text {
            r.texts[i].push(eval_text(&o.code, x).to_string());
        } else {
            r.ints[i].push(eval_int(&o.code, x));
        }
    }
}

// the GROUP BY values of the current combination as one text
fn group_key(q: &Query, x: &Ctx) -> String {
    let mut key = String::new();
    for (i, g) in q.group.iter().enumerate() {
        if q.group_text[i] {
            let s = eval_text(g, x);
            key += &format!("{}:{};", s.len(), s);
        } else {
            key += &format!("{};", eval_int(g, x));
        }
    }
    key
}

// Groups the combinations at bases and emits one output row per group; returns the number of groups.
fn grouped(q: &Query, r: &mut Result, x: &mut Ctx, bases: &[usize]) -> usize {
    let na = q.aggs.len();
    let mut firsts: Vec<Option<usize>> = Vec::new();
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut cnt: Vec<i64> = Vec::new();
    let mut total: Vec<i64> = Vec::new();
    let mut low: Vec<i64> = Vec::new();
    let mut high: Vec<i64> = Vec::new();
    let grow = |cnt: &mut Vec<i64>, total: &mut Vec<i64>, low: &mut Vec<i64>, high: &mut Vec<i64>| {
        for v in [cnt, total, low, high] {
            v.resize(v.len() + na, 0);
        }
    };
    if q.group.is_empty() {
        firsts.push(bases.first().copied());
        grow(&mut cnt, &mut total, &mut low, &mut high);
    }
    for &b in bases {
        x.base = Some(b);
        let mut g = 0;
        if !q.group.is_empty() {
            let key = group_key(q, x);
            match ids.get(&key) {
                Some(&at) => g = at,
                None => {
                    g = firsts.len();
                    ids.insert(key, g);
                    firsts.push(Some(b));
                    grow(&mut cnt, &mut total, &mut low, &mut high);
                }
            }
        }
        for (a, spec) in q.aggs.iter().enumerate() {
            let at = g * na + a;
            cnt[at] += 1;
            if spec.func != ast::AGG_COUNT {
                let v = eval_int(&spec.arg, x);
                total[at] += v;
                if cnt[at] == 1 || v < low[at] {
                    low[at] = v;
                }
                if cnt[at] == 1 || v > high[at] {
                    high[at] = v;
                }
            }
        }
    }
    let mut values: Vec<i64> = Vec::with_capacity(cnt.len());
    for at in 0..cnt.len() {
        let f = q.aggs[at % na].func;
        let v = if f == ast::AGG_COUNT {
            cnt[at]
        } else if f == ast::AGG_SUM {
            total[at]
        } else if f == ast::AGG_MIN {
            low[at]
        } else if f == ast::AGG_MAX {
            high[at]
        } else if cnt[at] > 0 {
            total[at] / cnt[at]
        } else {
            0
        };
        values.push(v);
    }
    x.aggs = values;
    for (g, &first) in firsts.iter().enumerate() {
        x.base = first;
        x.agg_base = g * na;
        emit_row(q, r, x);
    }
    firsts.len()
}

// the order of output rows a and b by the sort keys (Less when a comes first)
fn compare_rows(r: &Result, keys: &[plan::SortKey], a: usize, b: usize) -> Ordering {
    for k in keys {
        let c = if r.is_text[k.col] {
            r.texts[k.col][a].cmp(&r.texts[k.col][b])
        } else {
            r.ints[k.col][a].cmp(&r.ints[k.col][b])
        };
        if c != Ordering::Equal {
            if k.desc {
                return c.reverse();
            }
            return c;
        }
    }
    Ordering::Equal
}

pub fn run_select(db: &Db, q: &Query) -> Result {
    let mut r = new_result();
    add_columns(q, &mut r);
    let mut rows = candidates(db, q);
    let mut w = 1;
    for j in &q.joins {
        rows = join(db, q, &rows, w, j);
        w += 1;
    }
    let mut x = new_ctx(db, q, &rows);
    let mut bases: Vec<usize> = Vec::new();
    for c in 0..rows.len() / w {
        x.base = Some(c * w);
        if !q.has_filter || eval_int(&q.filter, &x) != 0 {
            bases.push(c * w);
        }
    }
    let n = if q.grouped {
        grouped(q, &mut r, &mut x, &bases)
    } else {
        for &b in &bases {
            x.base = Some(b);
            emit_row(q, &mut r, &x);
        }
        bases.len()
    };
    let mut order: Vec<usize> = (0..n).collect();
    if !q.keys.is_empty() {
        order.sort_by(|&a, &b| compare_rows(&r, &q.keys, a, b)); // stable
    }
    if q.has_limit && n as i64 > q.limit {
        order.truncate(q.limit.max(0) as usize);
    }
    r.order = order;
    r
}

// ---- changes ----

fn insert(db: &mut Db, ins: &ast::Insert, src: &str) -> Result {
    let at = match table::find_table(db, &ins.table) {
        Some(at) => at,
        None => return error(format!("unknown table {}", ins.table)),
    };
    let t = &mut db.tables[at];
    let n = t.cols.len();
    if ins.values.len() != n {
        return error("wrong number of values".to_string());
    }
    let mut ints: Vec<i64> = vec![0; n];
    let mut texts: Vec<String> = vec![String::new(); n];
    for (i, v) in ins.values.iter().enumerate() {
        let ok = match &v.e {
            Expr::Num(k) => {
                ints[i] = *k;
                !t.cols[i].is_text
            }
            Expr::Str(s) => {
                texts[i] = s.clone();
                t.cols[i].is_text
            }
            _ => false,
        };
        if !ok {
            return error(format!("type mismatch in {}", &src[v.start..v.end]));
        }
    }
    table::add_row(t, &ints, &texts);
    message("(1 rows inserted)".to_string())
}

fn update(db: &mut Db, q: &Query) -> Result {
    let rows = matching_rows(db, q);
    let ns = q.outs.len();
    let mut ints: Vec<i64> = vec![0; ns];
    let mut texts: Vec<String> = vec![String::new(); ns];
    for &row in &rows {
        // all new values from the old row first
        {
            let one = [row];
            let x = new_ctx(db, q, &one);
            for (i, o) in q.outs.iter().enumerate() {
                if o.is_text {
                    texts[i] = eval_text(&o.code, &x).to_string();
                } else {
                    ints[i] = eval_int(&o.code, &x);
                }
            }
        }
        let t = &mut db.tables[q.tables[0]];
        for (i, o) in q.outs.iter().enumerate() {
            if o.is_text {
                table::set_text(t, row, q.set_cols[i], &texts[i]);
            } else {
                table::set_int(t, row, q.set_cols[i], ints[i]);
            }
        }
    }
    message(format!("({} rows updated)", rows.len()))
}

fn delete(db: &mut Db, q: &Query) -> Result {
    let rows = matching_rows(db, q);
    let t = &mut db.tables[q.tables[0]];
    for &row in &rows {
        table::delete_row(t, row);
    }
    message(format!("({} rows deleted)", rows.len()))
}

fn create_index(db: &mut Db, c: &ast::CreateIndex) -> Result {
    let at = match table::find_table(db, &c.table) {
        Some(at) => at,
        None => return error(format!("unknown table {}", c.table)),
    };
    let t = &mut db.tables[at];
    let col = match table::col_index(t, &c.col) {
        Some(col) => col,
        None => return error(format!("unknown column {}", c.col)),
    };
    if !table::create_index(t, col) {
        return error("duplicate index".to_string());
    }
    message("(index created)".to_string())
}

// Parses, plans and runs one statement.
pub fn execute(db: &mut Db, src: &str) -> Result {
    let parsed = parser::parse(src);
    if !parsed.err.is_empty() {
        return error(parsed.err);
    }
    match &parsed.stmt {
        Stmt::SelectStmt(s) => {
            let q = plan::plan_select(db, s, src);
            if !q.err.is_empty() {
                return error(q.err);
            }
            run_select(db, &q)
        }
        Stmt::ExplainStmt(s) => {
            let q = plan::plan_select(db, s, src);
            if !q.err.is_empty() {
                return error(q.err);
            }
            let mut r = new_result();
            r.lines = plan::explain(db, &q);
            r
        }
        Stmt::InsertStmt(i) => insert(db, i, src),
        Stmt::UpdateStmt(u) => {
            let q = plan::plan_update(db, u, src);
            if !q.err.is_empty() {
                return error(q.err);
            }
            update(db, &q)
        }
        Stmt::DeleteStmt(d) => {
            let q = plan::plan_delete(db, d, src);
            if !q.err.is_empty() {
                return error(q.err);
            }
            delete(db, &q)
        }
        Stmt::IndexStmt(c) => create_index(db, c),
        Stmt::NoStmt => error("empty statement".to_string()),
    }
}
