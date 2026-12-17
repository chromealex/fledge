#include "plan.h"

#include <string.h>

typedef struct {
    Code *code;
    bool is_text;
} Bound;

typedef struct {
    const char *src;
    const TableVec *tables;
    const StrVec *names;
    int visible; /* only the first slots can be named (ON conditions) */
    bool aggs_ok;
    bool in_agg;
    AggSpecVec aggs;
    char *err;
} Binder;

typedef struct {
    bool ok;
    int slot;
    int col;
    bool is_text;
} ColPos;

/* ---- codes ---- */

static Code *new_code(CodeKind kind) {
    Code *c = xcalloc(1, sizeof *c);
    c->kind = kind;
    return c;
}

static Code *int_lit(int64_t v) {
    Code *c = new_code(C_INT_LIT);
    c->u.num = v;
    return c;
}

static Code *text_lit(const char *s) {
    Code *c = new_code(C_TEXT_LIT);
    c->u.text = s;
    return c;
}

static Code *op_code(CodeKind kind, int op, Code *a, Code *b) {
    Code *c = new_code(kind);
    c->u.op.op = op;
    c->u.op.a = a;
    c->u.op.b = b;
    return c;
}

static Query *new_query(void) {
    Query *q = xcalloc(1, sizeof *q);
    q->err = "";
    q->access.use_index = false;
    q->access.index = -1;
    q->access.col = -1;
    q->access.is_text = false;
    q->access.key_int = 0;
    q->access.key_text = "";
    q->has_filter = false;
    q->filter = int_lit(1);
    q->grouped = false;
    q->has_limit = false;
    q->limit = 0;
    return q;
}

static Binder new_binder(const char *src, const Query *q) {
    Binder b;
    memset(&b, 0, sizeof b);
    b.src = src;
    b.tables = &q->tables;
    b.names = &q->names;
    b.visible = q->tables.len;
    b.aggs_ok = false;
    b.in_agg = false;
    b.err = "";
    return b;
}

static void fail(Binder *b, char *msg) {
    if (b->err[0] == '\0')
        b->err = msg;
    else
        free(msg);
}

static char *text_of(const Binder *b, const Node *n) {
    return str_slice(b->src, n->start, n->end);
}

static void mismatch(Binder *b, const Node *n) {
    if (b->err[0] != '\0')
        return;
    char *text = text_of(b, n);
    fail(b, str_fmt("type mismatch in %s", text));
    free(text);
}

static Bound bad(void) {
    Bound r = {int_lit(0), false};
    return r;
}

static char *col_name(const char *qual, const char *col) {
    if (qual[0] == '\0')
        return str_dup(col);
    return str_fmt("%s.%s", qual, col);
}

/* Finds a column: table.col, or col alone if exactly one visible table has it. */
static ColPos resolve(Binder *b, const char *qual, const char *col) {
    ColPos none = {false, -1, -1, false};
    if (qual[0] != '\0') {
        for (int s = 0; s < b->visible; s++) {
            if (str_eq(b->names->data[s], qual)) {
                const Table *t = b->tables->data[s];
                int ci = col_index(t, col);
                if (ci < 0)
                    break;
                ColPos p = {true, s, ci, t->cols.data[ci].is_text};
                return p;
            }
        }
        char *name = col_name(qual, col);
        fail(b, str_fmt("unknown column %s", name));
        free(name);
        return none;
    }
    int found = -1;
    int found_col = -1;
    int count = 0;
    for (int s = 0; s < b->visible; s++) {
        int ci = col_index(b->tables->data[s], col);
        if (ci >= 0) {
            count += 1;
            if (found < 0) {
                found = s;
                found_col = ci;
            }
        }
    }
    if (count == 0) {
        fail(b, str_fmt("unknown column %s", col));
        return none;
    }
    if (count > 1) {
        fail(b, str_fmt("ambiguous column %s", col));
        return none;
    }
    ColPos p = {true, found, found_col, b->tables->data[found]->cols.data[found_col].is_text};
    return p;
}

static Code *col_code(ColPos p) {
    Code *c = new_code(p.is_text ? C_TEXT_COL : C_INT_COL);
    c->u.col.slot = p.slot;
    c->u.col.col = p.col;
    return c;
}

static Bound bind(Binder *b, const Node *n);

static Bound aggregate(Binder *b, const Node *n, int func, bool has_arg, const Node *arg) {
    if (!b->aggs_ok || b->in_agg) {
        fail(b, str_dup("aggregate not allowed here"));
        return bad();
    }
    Code *code = int_lit(0);
    if (has_arg) {
        b->in_agg = true;
        Bound x = bind(b, arg);
        b->in_agg = false;
        if (b->err[0] != '\0')
            return bad();
        if (x.is_text && func != AGG_COUNT) {
            mismatch(b, n);
            return bad();
        }
        code = x.code;
    }
    VEC_PUSH(&b->aggs, (AggSpec){func, code});
    Code *c = new_code(C_AGG_VAL);
    c->u.agg = b->aggs.len - 1;
    Bound r = {c, false};
    return r;
}

static Bound bound(Code *code, bool is_text) {
    Bound r = {code, is_text};
    return r;
}

static Bound binary(Binder *b, const Node *n, int op, Bound l, Bound r) {
    if (op == OP_CONTAINS || op == OP_STARTS) {
        if (!l.is_text || !r.is_text) {
            mismatch(b, n);
            return bad();
        }
        if (op == OP_CONTAINS)
            return bound(op_code(C_CONTAINS, op, l.code, r.code), false);
        return bound(op_code(C_STARTS, op, l.code, r.code), false);
    }
    if (op >= OP_EQ && op <= OP_GE) {
        if (l.is_text != r.is_text) {
            mismatch(b, n);
            return bad();
        }
        if (l.is_text)
            return bound(op_code(C_CMP_TEXT, op, l.code, r.code), false);
        return bound(op_code(C_CMP_INT, op, l.code, r.code), false);
    }
    /* arithmetic, AND, OR: integers only */
    if (l.is_text || r.is_text) {
        mismatch(b, n);
        return bad();
    }
    if (op == OP_AND)
        return bound(op_code(C_AND, op, l.code, r.code), false);
    if (op == OP_OR)
        return bound(op_code(C_OR, op, l.code, r.code), false);
    return bound(op_code(C_ARITH, op, l.code, r.code), false);
}

/* Binds an expression; on an error b->err is set and the result is a placeholder. */
static Bound bind(Binder *b, const Node *n) {
    if (b->err[0] != '\0')
        return bad();
    const Expr *e = &n->e;
    switch (e->kind) {
    case E_NUM:
        return bound(int_lit(e->u.num), false);
    case E_STR:
        return bound(text_lit(e->u.str), true);
    case E_COL: {
        ColPos p = resolve(b, e->u.col.table, e->u.col.col);
        if (!p.ok)
            return bad();
        return bound(col_code(p), p.is_text);
    }
    case E_UNARY: {
        Bound x = bind(b, e->u.op.a);
        if (b->err[0] != '\0')
            return bad();
        if (x.is_text) {
            mismatch(b, n);
            return bad();
        }
        if (e->u.op.op == OP_NEG)
            return bound(op_code(C_NEG, OP_NEG, x.code, NULL), false);
        return bound(op_code(C_NOT, OP_NOT, x.code, NULL), false);
    }
    case E_BINARY: {
        Bound l = bind(b, e->u.op.a);
        Bound r = bind(b, e->u.op.b);
        if (b->err[0] != '\0')
            return bad();
        return binary(b, n, e->u.op.op, l, r);
    }
    case E_AGG:
        return aggregate(b, n, e->u.op.op, true, e->u.op.a);
    case E_COUNT_STAR:
        return aggregate(b, n, AGG_COUNT, false, n);
    }
    return bad();
}

/* Binds a WHERE condition, which must be an integer. */
static Code *bind_cond(Binder *b, const Node *n) {
    b->aggs_ok = false;
    Bound x = bind(b, n);
    if (b->err[0] == '\0' && x.is_text)
        mismatch(b, n);
    return x.code;
}

static bool add_table(Query *q, const Db *db, const char *name) {
    int at = find_table(db, name);
    if (at < 0) {
        q->err = str_fmt("unknown table %s", name);
        return false;
    }
    VEC_PUSH(&q->tables, db->tables.data[at]);
    VEC_PUSH(&q->names, (char *)name);
    return true;
}

/* ---- access path ---- */

/* the conjuncts of a chain of AND, in source order */
static void conjuncts(const Node *n, NodeVec *out) {
    if (n->e.kind == E_BINARY && n->e.u.op.op == OP_AND) {
        conjuncts(n->e.u.op.a, out);
        conjuncts(n->e.u.op.b, out);
        return;
    }
    VEC_PUSH(out, (Node *)n);
}

/* Uses an index for "col = literal" when col is an indexed column of the first table. */
static bool try_index(Binder *b, Query *q, const Node *col, const Node *lit) {
    if (col->e.kind != E_COL)
        return false;
    const char *qual = col->e.u.col.table;
    const char *name = col->e.u.col.col;
    bool is_lit = false;
    int64_t key_int = 0;
    const char *key_text = "";
    if (lit->e.kind == E_NUM) {
        is_lit = true;
        key_int = lit->e.u.num;
    } else if (lit->e.kind == E_STR) {
        is_lit = true;
        key_text = lit->e.u.str;
    }
    if (!is_lit)
        return false;
    ColPos p = resolve(b, qual, name);
    if (!p.ok || p.slot != 0)
        return false;
    int at = find_index(q->tables.data[0], p.col);
    if (at < 0)
        return false;
    q->access.use_index = true;
    q->access.index = at;
    q->access.col = p.col;
    q->access.is_text = p.is_text;
    q->access.key_int = key_int;
    q->access.key_text = key_text;
    return true;
}

static void choose_access(Binder *b, Query *q, bool has_where, const Node *cond) {
    if (!has_where)
        return;
    NodeVec parts = {NULL, 0, 0};
    conjuncts(cond, &parts);
    for (int i = 0; i < parts.len; i++) {
        const Node *n = parts.data[i];
        if (n->e.kind == E_BINARY && n->e.u.op.op == OP_EQ &&
            (try_index(b, q, n->e.u.op.a, n->e.u.op.b) || try_index(b, q, n->e.u.op.b, n->e.u.op.a)))
            break;
    }
    VEC_FREE(&parts);
}

/* ---- statements ---- */

static void plan_join(Binder *b, Query *q, int k, const Join *j) {
    int slot = k + 1;
    b->visible = slot + 1;
    b->aggs_ok = false;
    const char *lq = "";
    const char *lc = "";
    const char *rq = "";
    const char *rc = "";
    char *right_text = NULL;
    if (j->cond->e.kind == E_BINARY) {
        const Node *l = j->cond->e.u.op.a;
        const Node *r = j->cond->e.u.op.b;
        if (l->e.kind == E_COL) {
            lq = l->e.u.col.table;
            lc = l->e.u.col.col;
        }
        if (r->e.kind == E_COL) {
            rq = r->e.u.col.table;
            rc = r->e.u.col.col;
        }
        right_text = text_of(b, r);
    }
    ColPos lp = resolve(b, lq, lc);
    if (!lp.ok)
        goto done;
    ColPos rp = resolve(b, rq, rc);
    if (!rp.ok)
        goto done;
    ColPos mine = lp;
    ColPos other = rp;
    if (rp.slot == slot && lp.slot < slot) {
        mine = rp;
        other = lp;
    } else if (!(lp.slot == slot && rp.slot < slot)) {
        fail(b, str_fmt("unknown column %s", right_text ? right_text : ""));
        goto done;
    }
    if (mine.is_text != other.is_text) {
        mismatch(b, j->cond);
        goto done;
    }
    int index = find_index(q->tables.data[slot], mine.col);
    VEC_PUSH(&q->joins, (JoinPlan){slot, mine.col, other.slot, other.col, mine.is_text, index});
done:
    free(right_text);
}

static void plan_order(Query *q, const Select *s) {
    for (int k = 0; k < s->order.len; k++) {
        const OrderItem *o = &s->order.data[k];
        int col = -1;
        if (o->name[0] == '\0') {
            if (o->position >= 1 && o->position <= q->outs.len)
                col = (int)o->position - 1;
        } else {
            for (int i = 0; i < q->outs.len; i++) {
                if (str_eq(q->outs.data[i].name, o->name)) {
                    col = i;
                    break;
                }
            }
        }
        if (col < 0) {
            if (o->name[0] == '\0')
                q->err = str_fmt("unknown column %lld", (long long)o->position);
            else
                q->err = str_fmt("unknown column %s", o->name);
            return;
        }
        VEC_PUSH(&q->keys, (SortKey){col, o->desc});
    }
}

Query *plan_select(const Db *db, const Select *s, const char *src) {
    Query *q = new_query();
    if (!add_table(q, db, s->table))
        return q;
    for (int k = 0; k < s->joins.len; k++)
        if (!add_table(q, db, s->joins.data[k].table))
            return q;
    Binder binder = new_binder(src, q);
    Binder *b = &binder;
    if (s->star) {
        for (int slot = 0; slot < q->tables.len; slot++) {
            const Table *t = q->tables.data[slot];
            for (int ci = 0; ci < t->cols.len; ci++) {
                ColPos p = {true, slot, ci, t->cols.data[ci].is_text};
                char *name = str_fmt("%s.%s", t->name, t->cols.data[ci].name);
                VEC_PUSH(&q->outs, (OutCol){name, col_code(p), p.is_text});
            }
        }
    } else {
        for (int i = 0; i < s->items.len; i++) {
            const Item *it = &s->items.data[i];
            b->aggs_ok = true;
            Bound x = bind(b, it->expr);
            const char *name = it->text;
            if (it->alias[0] != '\0')
                name = it->alias;
            VEC_PUSH(&q->outs, (OutCol){name, x.code, x.is_text});
        }
    }
    for (int k = 0; k < s->joins.len; k++)
        if (b->err[0] == '\0')
            plan_join(b, q, k, &s->joins.data[k]);
    b->visible = q->tables.len;
    if (s->has_where) {
        q->has_filter = true;
        q->filter = bind_cond(b, s->cond);
    }
    for (int i = 0; i < s->group.len; i++) {
        b->aggs_ok = false;
        Bound x = bind(b, s->group.data[i]);
        VEC_PUSH(&q->group, x.code);
        VEC_PUSH(&q->group_text, x.is_text);
    }
    if (b->err[0] != '\0') {
        q->err = b->err;
        return q;
    }
    q->aggs = b->aggs;
    q->grouped = q->group.len > 0 || q->aggs.len > 0;
    plan_order(q, s);
    if (q->err[0] != '\0')
        return q;
    q->has_limit = s->has_limit;
    q->limit = s->limit;
    choose_access(b, q, s->has_where, s->cond);
    return q;
}

Query *plan_update(const Db *db, const Update *u, const char *src) {
    Query *q = new_query();
    if (!add_table(q, db, u->table))
        return q;
    Binder binder = new_binder(src, q);
    Binder *b = &binder;
    const Table *t = q->tables.data[0];
    for (int i = 0; i < u->sets.len; i++) {
        const Assign *a = &u->sets.data[i];
        int ci = col_index(t, a->col);
        if (ci < 0) {
            fail(b, str_fmt("unknown column %s", a->col));
            break;
        }
        b->aggs_ok = false;
        Bound x = bind(b, a->expr);
        if (b->err[0] == '\0' && x.is_text != t->cols.data[ci].is_text)
            mismatch(b, a->expr);
        VEC_PUSH(&q->outs, (OutCol){a->col, x.code, x.is_text});
        VEC_PUSH(&q->set_cols, ci);
    }
    if (u->has_where) {
        q->has_filter = true;
        q->filter = bind_cond(b, u->cond);
    }
    if (b->err[0] != '\0') {
        q->err = b->err;
        return q;
    }
    choose_access(b, q, u->has_where, u->cond);
    return q;
}

Query *plan_delete(const Db *db, const Delete *d, const char *src) {
    Query *q = new_query();
    if (!add_table(q, db, d->table))
        return q;
    Binder binder = new_binder(src, q);
    Binder *b = &binder;
    if (d->has_where) {
        q->has_filter = true;
        q->filter = bind_cond(b, d->cond);
    }
    if (b->err[0] != '\0') {
        q->err = b->err;
        return q;
    }
    choose_access(b, q, d->has_where, d->cond);
    return q;
}

StrVec explain(const Query *q) {
    StrVec lines = {NULL, 0, 0};
    const Table *t = q->tables.data[0];
    if (q->access.use_index) {
        char *value;
        if (q->access.is_text)
            value = str_fmt("'%s'", q->access.key_text);
        else
            value = str_fmt("%lld", (long long)q->access.key_int);
        VEC_PUSH(&lines, str_fmt("index %s.%s = %s", t->name, t->cols.data[q->access.col].name, value));
        free(value);
    } else {
        VEC_PUSH(&lines, str_fmt("scan %s", t->name));
    }
    for (int i = 0; i < q->joins.len; i++) {
        const JoinPlan *j = &q->joins.data[i];
        const Table *jt = q->tables.data[j->slot];
        const char *how = "hash";
        if (j->index >= 0)
            how = "index";
        VEC_PUSH(&lines, str_fmt("join %s by %s %s.%s", jt->name, how, jt->name, jt->cols.data[j->col].name));
    }
    if (q->has_filter)
        VEC_PUSH(&lines, str_dup("filter"));
    if (q->group.len > 0)
        VEC_PUSH(&lines, str_fmt("group by %d columns", q->group.len));
    else if (q->aggs.len > 0)
        VEC_PUSH(&lines, str_dup("aggregate"));
    if (q->keys.len > 0)
        VEC_PUSH(&lines, str_fmt("sort by %d keys", q->keys.len));
    if (q->has_limit)
        VEC_PUSH(&lines, str_fmt("limit %lld", (long long)q->limit));
    return lines;
}
