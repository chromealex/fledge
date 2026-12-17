#include "plan.hpp"

namespace plan {

namespace {

CodePtr int_lit(std::int64_t v) {
    auto c = std::make_shared<Code>();
    c->kind = CodeKind::IntLit;
    c->num = v;
    return c;
}

CodePtr text_lit(const std::string& s) {
    auto c = std::make_shared<Code>();
    c->kind = CodeKind::TextLit;
    c->text = s;
    return c;
}

CodePtr column(CodeKind kind, int slot, int col) {
    auto c = std::make_shared<Code>();
    c->kind = kind;
    c->slot = slot;
    c->col = col;
    return c;
}

CodePtr agg_val(int i) {
    auto c = std::make_shared<Code>();
    c->kind = CodeKind::AggVal;
    c->agg = i;
    return c;
}

CodePtr unary(CodeKind kind, const CodePtr& a) {
    auto c = std::make_shared<Code>();
    c->kind = kind;
    c->a = a;
    return c;
}

CodePtr binary(CodeKind kind, int op, const CodePtr& a, const CodePtr& b) {
    auto c = std::make_shared<Code>();
    c->kind = kind;
    c->op = op;
    c->a = a;
    c->b = b;
    return c;
}

Query new_query() {
    Query q;
    q.filter = int_lit(1);
    return q;
}

Binder new_binder(const std::string& src, const Query& q) {
    Binder b;
    b.src = src;
    b.tables = q.tables;
    b.names = q.names;
    b.visible = static_cast<int>(q.tables.size());
    return b;
}

void fail(Binder& b, const std::string& msg) {
    if (b.err.empty()) {
        b.err = msg;
    }
}

std::string text_of(const Binder& b, const ast::Node& n) {
    return b.src.substr(n.start, n.end - n.start);
}

void mismatch(Binder& b, const ast::Node& n) {
    fail(b, "type mismatch in " + text_of(b, n));
}

Bound bad() {
    return Bound{int_lit(0), false};
}

std::string col_name(const std::string& qual, const std::string& col) {
    if (qual.empty()) {
        return col;
    }
    return qual + "." + col;
}

// Finds a column: table.col, or col alone if exactly one visible table has it.
ColPos resolve(Binder& b, const std::string& qual, const std::string& col) {
    ColPos none;
    if (!qual.empty()) {
        for (int s = 0; s < b.visible; ++s) {
            if (b.names[s] == qual) {
                int ci = table::col_index(*b.tables[s], col);
                if (ci < 0) {
                    break;
                }
                return ColPos{true, s, ci, b.tables[s]->cols[ci].is_text};
            }
        }
        fail(b, "unknown column " + col_name(qual, col));
        return none;
    }
    int found = -1;
    int found_col = -1;
    int count = 0;
    for (int s = 0; s < b.visible; ++s) {
        int ci = table::col_index(*b.tables[s], col);
        if (ci >= 0) {
            count += 1;
            if (found < 0) {
                found = s;
                found_col = ci;
            }
        }
    }
    if (count == 0) {
        fail(b, "unknown column " + col);
        return none;
    }
    if (count > 1) {
        fail(b, "ambiguous column " + col);
        return none;
    }
    return ColPos{true, found, found_col, b.tables[found]->cols[found_col].is_text};
}

CodePtr col_code(const ColPos& p) {
    if (p.is_text) {
        return column(CodeKind::TextCol, p.slot, p.col);
    }
    return column(CodeKind::IntCol, p.slot, p.col);
}

Bound aggregate(Binder& b, const ast::Node& n, int func, bool has_arg, const ast::Node& arg) {
    if (!b.aggs_ok || b.in_agg) {
        fail(b, "aggregate not allowed here");
        return bad();
    }
    CodePtr code = int_lit(0);
    if (has_arg) {
        b.in_agg = true;
        Bound x = bind(b, arg);
        b.in_agg = false;
        if (!b.err.empty()) {
            return bad();
        }
        if (x.is_text && func != ast::AGG_COUNT) {
            mismatch(b, n);
            return bad();
        }
        code = x.code;
    }
    b.aggs.push_back(AggSpec{func, code});
    return Bound{agg_val(static_cast<int>(b.aggs.size()) - 1), false};
}

Bound binary_bound(Binder& b, const ast::Node& n, int op, const Bound& l, const Bound& r) {
    if (op == ast::OP_CONTAINS || op == ast::OP_STARTS) {
        if (!l.is_text || !r.is_text) {
            mismatch(b, n);
            return bad();
        }
        if (op == ast::OP_CONTAINS) {
            return Bound{binary(CodeKind::Contains, 0, l.code, r.code), false};
        }
        return Bound{binary(CodeKind::Starts, 0, l.code, r.code), false};
    }
    if (op >= ast::OP_EQ && op <= ast::OP_GE) {
        if (l.is_text != r.is_text) {
            mismatch(b, n);
            return bad();
        }
        if (l.is_text) {
            return Bound{binary(CodeKind::CmpText, op, l.code, r.code), false};
        }
        return Bound{binary(CodeKind::CmpInt, op, l.code, r.code), false};
    }
    // arithmetic, AND, OR: integers only
    if (l.is_text || r.is_text) {
        mismatch(b, n);
        return bad();
    }
    if (op == ast::OP_AND) {
        return Bound{binary(CodeKind::And, 0, l.code, r.code), false};
    }
    if (op == ast::OP_OR) {
        return Bound{binary(CodeKind::Or, 0, l.code, r.code), false};
    }
    return Bound{binary(CodeKind::Arith, op, l.code, r.code), false};
}

}  // namespace

// Binds an expression; on an error b.err is set and the result is a placeholder.
Bound bind(Binder& b, const ast::Node& n) {
    if (!b.err.empty()) {
        return bad();
    }
    const ast::Expr& e = *n.e;
    switch (e.kind) {
        case ast::ExprKind::Num:
            return Bound{int_lit(e.num), false};
        case ast::ExprKind::Str:
            return Bound{text_lit(e.text), true};
        case ast::ExprKind::Col: {
            ColPos p = resolve(b, e.text, e.col);
            if (!p.ok) {
                return bad();
            }
            return Bound{col_code(p), p.is_text};
        }
        case ast::ExprKind::Unary: {
            Bound x = bind(b, e.a);
            if (!b.err.empty()) {
                return bad();
            }
            if (x.is_text) {
                mismatch(b, n);
                return bad();
            }
            if (e.op == ast::OP_NEG) {
                return Bound{unary(CodeKind::Neg, x.code), false};
            }
            return Bound{unary(CodeKind::Not, x.code), false};
        }
        case ast::ExprKind::Binary: {
            Bound l = bind(b, e.a);
            Bound r = bind(b, e.b);
            if (!b.err.empty()) {
                return bad();
            }
            return binary_bound(b, n, e.op, l, r);
        }
        case ast::ExprKind::Agg:
            return aggregate(b, n, e.op, true, e.a);
        case ast::ExprKind::CountStar:
            return aggregate(b, n, ast::AGG_COUNT, false, n);
    }
    return bad();
}

namespace {

// Binds a WHERE condition, which must be an integer.
CodePtr bind_cond(Binder& b, const ast::Node& n) {
    b.aggs_ok = false;
    Bound x = bind(b, n);
    if (b.err.empty() && x.is_text) {
        mismatch(b, n);
    }
    return x.code;
}

bool add_table(Query& q, const table::Db& db, const std::string& name) {
    int at = table::find_table(db, name);
    if (at < 0) {
        q.err = "unknown table " + name;
        return false;
    }
    q.tables.push_back(db.tables[at]);
    q.names.push_back(name);
    return true;
}

// ---- access path ----

// the conjuncts of a chain of AND, in source order
void conjuncts(const ast::Node& n, std::vector<ast::Node>& out) {
    if (n.e->kind == ast::ExprKind::Binary && n.e->op == ast::OP_AND) {
        conjuncts(n.e->a, out);
        conjuncts(n.e->b, out);
        return;
    }
    out.push_back(n);
}

// Uses an index for "col = literal" when col is an indexed column of the first table.
bool try_index(Binder& b, Query& q, const ast::Node& col, const ast::Node& lit) {
    if (col.e->kind != ast::ExprKind::Col) {
        return false;
    }
    const std::string& qual = col.e->text;
    const std::string& name = col.e->col;
    bool is_lit = false;
    std::int64_t key_int = 0;
    std::string key_text;
    if (lit.e->kind == ast::ExprKind::Num) {
        is_lit = true;
        key_int = lit.e->num;
    } else if (lit.e->kind == ast::ExprKind::Str) {
        is_lit = true;
        key_text = lit.e->text;
    }
    if (!is_lit) {
        return false;
    }
    ColPos p = resolve(b, qual, name);
    if (!p.ok || p.slot != 0) {
        return false;
    }
    int at = table::find_index(*q.tables[0], p.col);
    if (at < 0) {
        return false;
    }
    q.access.use_index = true;
    q.access.index = at;
    q.access.col = p.col;
    q.access.is_text = p.is_text;
    q.access.key_int = key_int;
    q.access.key_text = key_text;
    return true;
}

void choose_access(Binder& b, Query& q, bool has_where, const ast::Node& cond) {
    if (!has_where) {
        return;
    }
    std::vector<ast::Node> parts;
    conjuncts(cond, parts);
    for (const ast::Node& n : parts) {
        if (n.e->kind == ast::ExprKind::Binary) {
            const ast::Node& a = n.e->a;
            const ast::Node& c = n.e->b;
            if (n.e->op == ast::OP_EQ && (try_index(b, q, a, c) || try_index(b, q, c, a))) {
                return;
            }
        }
    }
}

// ---- statements ----

void plan_join(Binder& b, Query& q, int k, const ast::Join& j) {
    int slot = k + 1;
    b.visible = slot + 1;
    b.aggs_ok = false;
    std::string lq;
    std::string lc;
    std::string rq;
    std::string rc;
    std::string right_text;
    if (j.cond.e->kind == ast::ExprKind::Binary) {
        const ast::Node& l = j.cond.e->a;
        const ast::Node& r = j.cond.e->b;
        if (l.e->kind == ast::ExprKind::Col) {
            lq = l.e->text;
            lc = l.e->col;
        }
        if (r.e->kind == ast::ExprKind::Col) {
            rq = r.e->text;
            rc = r.e->col;
        }
        right_text = text_of(b, r);
    }
    ColPos lp = resolve(b, lq, lc);
    if (!lp.ok) {
        return;
    }
    ColPos rp = resolve(b, rq, rc);
    if (!rp.ok) {
        return;
    }
    ColPos mine = lp;
    ColPos other = rp;
    if (rp.slot == slot && lp.slot < slot) {
        mine = rp;
        other = lp;
    } else if (!(lp.slot == slot && rp.slot < slot)) {
        fail(b, "unknown column " + right_text);
        return;
    }
    if (mine.is_text != other.is_text) {
        mismatch(b, j.cond);
        return;
    }
    int index = table::find_index(*q.tables[slot], mine.col);
    q.joins.push_back(JoinPlan{slot, mine.col, other.slot, other.col, mine.is_text, index});
}

void plan_order(Query& q, const ast::Select& s) {
    for (const ast::OrderItem& o : s.order) {
        int col = -1;
        if (o.name.empty()) {
            if (o.position >= 1 && o.position <= static_cast<std::int64_t>(q.outs.size())) {
                col = static_cast<int>(o.position) - 1;
            }
        } else {
            for (int i = 0; i < static_cast<int>(q.outs.size()); ++i) {
                if (q.outs[i].name == o.name) {
                    col = i;
                    break;
                }
            }
        }
        if (col < 0) {
            if (o.name.empty()) {
                q.err = "unknown column " + std::to_string(o.position);
            } else {
                q.err = "unknown column " + o.name;
            }
            return;
        }
        q.keys.push_back(SortKey{col, o.desc});
    }
}

}  // namespace

// Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
Query plan_select(const table::Db& db, const ast::Select& s, const std::string& src) {
    Query q = new_query();
    if (!add_table(q, db, s.table)) {
        return q;
    }
    for (const ast::Join& j : s.joins) {
        if (!add_table(q, db, j.table)) {
            return q;
        }
    }
    Binder b = new_binder(src, q);
    if (s.star) {
        for (int slot = 0; slot < static_cast<int>(q.tables.size()); ++slot) {
            const table::Table& t = *q.tables[slot];
            for (int ci = 0; ci < static_cast<int>(t.cols.size()); ++ci) {
                ColPos p{true, slot, ci, t.cols[ci].is_text};
                q.outs.push_back(OutCol{t.name + "." + t.cols[ci].name, col_code(p), p.is_text});
            }
        }
    } else {
        for (const ast::Item& it : s.items) {
            b.aggs_ok = true;
            Bound x = bind(b, it.expr);
            std::string name = it.text;
            if (!it.alias.empty()) {
                name = it.alias;
            }
            q.outs.push_back(OutCol{name, x.code, x.is_text});
        }
    }
    for (int k = 0; k < static_cast<int>(s.joins.size()); ++k) {
        if (b.err.empty()) {
            plan_join(b, q, k, s.joins[k]);
        }
    }
    b.visible = static_cast<int>(q.tables.size());
    if (s.has_where) {
        q.has_filter = true;
        q.filter = bind_cond(b, s.cond);
    }
    for (const ast::Node& g : s.group) {
        b.aggs_ok = false;
        Bound x = bind(b, g);
        q.group.push_back(x.code);
        q.group_text.push_back(x.is_text);
    }
    if (!b.err.empty()) {
        q.err = b.err;
        return q;
    }
    q.aggs = b.aggs;
    q.grouped = !q.group.empty() || !q.aggs.empty();
    plan_order(q, s);
    if (!q.err.empty()) {
        return q;
    }
    q.has_limit = s.has_limit;
    q.limit = s.limit;
    choose_access(b, q, s.has_where, s.cond);
    return q;
}

// Plans UPDATE: outs[i] is the new value of column set_cols[i].
Query plan_update(const table::Db& db, const ast::Update& u, const std::string& src) {
    Query q = new_query();
    if (!add_table(q, db, u.table)) {
        return q;
    }
    Binder b = new_binder(src, q);
    const table::Table& t = *q.tables[0];
    for (const ast::Assign& a : u.sets) {
        int ci = table::col_index(t, a.col);
        if (ci < 0) {
            fail(b, "unknown column " + a.col);
            break;
        }
        b.aggs_ok = false;
        Bound x = bind(b, a.expr);
        if (b.err.empty() && x.is_text != t.cols[ci].is_text) {
            mismatch(b, a.expr);
        }
        q.outs.push_back(OutCol{a.col, x.code, x.is_text});
        q.set_cols.push_back(ci);
    }
    if (u.has_where) {
        q.has_filter = true;
        q.filter = bind_cond(b, u.cond);
    }
    if (!b.err.empty()) {
        q.err = b.err;
        return q;
    }
    choose_access(b, q, u.has_where, u.cond);
    return q;
}

Query plan_delete(const table::Db& db, const ast::Delete& d, const std::string& src) {
    Query q = new_query();
    if (!add_table(q, db, d.table)) {
        return q;
    }
    Binder b = new_binder(src, q);
    if (d.has_where) {
        q.has_filter = true;
        q.filter = bind_cond(b, d.cond);
    }
    if (!b.err.empty()) {
        q.err = b.err;
        return q;
    }
    choose_access(b, q, d.has_where, d.cond);
    return q;
}

// The lines EXPLAIN prints.
std::vector<std::string> explain(const Query& q) {
    std::vector<std::string> lines;
    const table::Table& t = *q.tables[0];
    if (q.access.use_index) {
        std::string value = std::to_string(q.access.key_int);
        if (q.access.is_text) {
            value = "'" + q.access.key_text + "'";
        }
        lines.push_back("index " + t.name + "." + t.cols[q.access.col].name + " = " + value);
    } else {
        lines.push_back("scan " + t.name);
    }
    for (const JoinPlan& j : q.joins) {
        const table::Table& jt = *q.tables[j.slot];
        std::string how = "hash";
        if (j.index >= 0) {
            how = "index";
        }
        lines.push_back("join " + jt.name + " by " + how + " " + jt.name + "." + jt.cols[j.col].name);
    }
    if (q.has_filter) {
        lines.push_back("filter");
    }
    if (!q.group.empty()) {
        lines.push_back("group by " + std::to_string(q.group.size()) + " columns");
    } else if (!q.aggs.empty()) {
        lines.push_back("aggregate");
    }
    if (!q.keys.empty()) {
        lines.push_back("sort by " + std::to_string(q.keys.size()) + " keys");
    }
    if (q.has_limit) {
        lines.push_back("limit " + std::to_string(q.limit));
    }
    return lines;
}

}  // namespace plan
