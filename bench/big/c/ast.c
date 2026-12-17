#include "ast.h"

#include <string.h>

Node *node(Expr e, int start, int end) {
    Node *n = xmalloc(sizeof *n);
    n->e = e;
    n->start = start;
    n->end = end;
    return n;
}

Expr num_expr(int64_t v) {
    Expr e;
    memset(&e, 0, sizeof e);
    e.kind = E_NUM;
    e.u.num = v;
    return e;
}

Expr str_expr(char *s) {
    Expr e;
    memset(&e, 0, sizeof e);
    e.kind = E_STR;
    e.u.str = s;
    return e;
}

Expr col_expr(char *table, char *col) {
    Expr e;
    memset(&e, 0, sizeof e);
    e.kind = E_COL;
    e.u.col.table = table;
    e.u.col.col = col;
    return e;
}

Expr unary_expr(int op, Node *a) {
    Expr e;
    memset(&e, 0, sizeof e);
    e.kind = E_UNARY;
    e.u.op.op = op;
    e.u.op.a = a;
    return e;
}

Expr binary_expr(int op, Node *a, Node *b) {
    Expr e;
    memset(&e, 0, sizeof e);
    e.kind = E_BINARY;
    e.u.op.op = op;
    e.u.op.a = a;
    e.u.op.b = b;
    return e;
}

Expr agg_expr(int func, Node *a) {
    Expr e;
    memset(&e, 0, sizeof e);
    e.kind = E_AGG;
    e.u.op.op = func;
    e.u.op.a = a;
    return e;
}

Expr count_star_expr(void) {
    Expr e;
    memset(&e, 0, sizeof e);
    e.kind = E_COUNT_STAR;
    return e;
}

/* a placeholder for missing parts */
Node *empty_node(void) {
    return node(num_expr(0), 0, 0);
}

Select *new_select(void) {
    Select *s = xcalloc(1, sizeof *s);
    s->star = false;
    s->table = "";
    s->has_where = false;
    s->cond = empty_node();
    s->has_limit = false;
    s->limit = 0;
    return s;
}

const char *op_name(int op) {
    switch (op) {
    case OP_ADD: return "+";
    case OP_SUB: return "-";
    case OP_MUL: return "*";
    case OP_DIV: return "/";
    case OP_MOD: return "%";
    case OP_EQ: return "=";
    case OP_NE: return "!=";
    case OP_LT: return "<";
    case OP_LE: return "<=";
    case OP_GT: return ">";
    case OP_GE: return ">=";
    case OP_AND: return "AND";
    case OP_OR: return "OR";
    case OP_CONTAINS: return "CONTAINS";
    case OP_STARTS: return "STARTS";
    case OP_NEG: return "-";
    case OP_NOT: return "NOT";
    default: return "?";
    }
}

const char *agg_name(int f) {
    switch (f) {
    case AGG_COUNT: return "COUNT";
    case AGG_SUM: return "SUM";
    case AGG_MIN: return "MIN";
    case AGG_MAX: return "MAX";
    default: return "AVG";
    }
}

/* The tree as text with full parentheses, for tests. */
char *show(const Node *n) {
    const Expr *e = &n->e;
    switch (e->kind) {
    case E_NUM:
        return str_fmt("%lld", (long long)e->u.num);
    case E_STR:
        return str_fmt("'%s'", e->u.str);
    case E_COL:
        if (e->u.col.table[0] == '\0')
            return str_dup(e->u.col.col);
        return str_fmt("%s.%s", e->u.col.table, e->u.col.col);
    case E_UNARY: {
        char *a = show(e->u.op.a);
        char *s = str_fmt("(%s %s)", op_name(e->u.op.op), a);
        free(a);
        return s;
    }
    case E_BINARY: {
        char *a = show(e->u.op.a);
        char *b = show(e->u.op.b);
        char *s = str_fmt("(%s %s %s)", a, op_name(e->u.op.op), b);
        free(a);
        free(b);
        return s;
    }
    case E_AGG: {
        char *a = show(e->u.op.a);
        char *s = str_fmt("%s(%s)", agg_name(e->u.op.op), a);
        free(a);
        return s;
    }
    case E_COUNT_STAR:
        return str_dup("COUNT(*)");
    }
    return str_dup("?");
}
