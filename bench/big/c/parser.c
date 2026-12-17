/* After the first error the parser sees only the end token, so every loop stops quickly. */
#include "parser.h"

#include "lexer.h"

typedef struct {
    const char *src;
    TokenVec toks;
    int pos;
    char *err;
} Parser;

static const Token *peek(const Parser *p) {
    if (p->err[0] != '\0')
        return &p->toks.data[p->toks.len - 1];
    return &p->toks.data[p->pos];
}

/* records "unexpected TOKEN at N" for the current token, unless there is an error already */
static void fail(Parser *p) {
    if (p->err[0] == '\0') {
        const Token *t = &p->toks.data[p->pos];
        p->err = str_fmt("unexpected %s at %d", t->text, t->pos);
    }
}

static const Token *advance(Parser *p) {
    const Token *t = peek(p);
    if (p->err[0] == '\0' && t->kind != TEnd)
        p->pos += 1;
    return t;
}

/* end of the last token taken */
static int last_end(const Parser *p) {
    if (p->pos == 0)
        return 0;
    return p->toks.data[p->pos - 1].end;
}

static bool is_kw(const Parser *p, const char *w) {
    const Token *t = peek(p);
    return t->kind == TKeyword && str_eq(t->word, w);
}

static bool is_sym(const Parser *p, const char *s) {
    const Token *t = peek(p);
    return t->kind == TSym && str_eq(t->text, s);
}

static bool accept_kw(Parser *p, const char *w) {
    if (is_kw(p, w)) {
        advance(p);
        return true;
    }
    return false;
}

static bool accept_sym(Parser *p, const char *s) {
    if (is_sym(p, s)) {
        advance(p);
        return true;
    }
    return false;
}

static void expect_kw(Parser *p, const char *w) {
    if (!accept_kw(p, w))
        fail(p);
}

static void expect_sym(Parser *p, const char *s) {
    if (!accept_sym(p, s))
        fail(p);
}

static char *expect_ident(Parser *p) {
    const Token *t = peek(p);
    if (t->kind == TIdent) {
        advance(p);
        return t->text;
    }
    fail(p);
    return "";
}

static int64_t expect_int(Parser *p) {
    const Token *t = peek(p);
    if (t->kind == TNum) {
        advance(p);
        return t->num;
    }
    fail(p);
    return 0;
}

/* ---- expressions ---- */

static Node *and_expr(Parser *p);
static Node *not_expr(Parser *p);
static Node *cmp_expr(Parser *p);
static Node *sum_expr(Parser *p);
static Node *prod_expr(Parser *p);
static Node *unary(Parser *p);
static Node *atom(Parser *p);

/* expr := and {OR and} */
static Node *expr(Parser *p) {
    Node *left = and_expr(p);
    while (accept_kw(p, "OR")) {
        Node *right = and_expr(p);
        left = node(binary_expr(OP_OR, left, right), left->start, right->end);
    }
    return left;
}

/* and := not {AND not} */
static Node *and_expr(Parser *p) {
    Node *left = not_expr(p);
    while (accept_kw(p, "AND")) {
        Node *right = not_expr(p);
        left = node(binary_expr(OP_AND, left, right), left->start, right->end);
    }
    return left;
}

/* not := NOT not | cmp */
static Node *not_expr(Parser *p) {
    int start = peek(p)->pos;
    if (accept_kw(p, "NOT")) {
        Node *inner = not_expr(p);
        return node(unary_expr(OP_NOT, inner), start, inner->end);
    }
    return cmp_expr(p);
}

/* the comparison operator at the current token, or 0 */
static int cmp_op(const Parser *p) {
    const Token *t = peek(p);
    if (t->kind == TKeyword) {
        if (str_eq(t->word, "CONTAINS"))
            return OP_CONTAINS;
        if (str_eq(t->word, "STARTS"))
            return OP_STARTS;
        return 0;
    }
    if (t->kind != TSym)
        return 0;
    if (str_eq(t->text, "="))
        return OP_EQ;
    if (str_eq(t->text, "!="))
        return OP_NE;
    if (str_eq(t->text, "<"))
        return OP_LT;
    if (str_eq(t->text, "<="))
        return OP_LE;
    if (str_eq(t->text, ">"))
        return OP_GT;
    if (str_eq(t->text, ">="))
        return OP_GE;
    return 0;
}

/* cmp := sum [op sum] */
static Node *cmp_expr(Parser *p) {
    Node *left = sum_expr(p);
    int op = cmp_op(p);
    if (op == 0)
        return left;
    advance(p);
    Node *right = sum_expr(p);
    return node(binary_expr(op, left, right), left->start, right->end);
}

/* sum := prod {(+|-) prod} */
static Node *sum_expr(Parser *p) {
    Node *left = prod_expr(p);
    for (;;) {
        int op = 0;
        if (is_sym(p, "+"))
            op = OP_ADD;
        else if (is_sym(p, "-"))
            op = OP_SUB;
        else
            break;
        advance(p);
        Node *right = prod_expr(p);
        left = node(binary_expr(op, left, right), left->start, right->end);
    }
    return left;
}

/* prod := unary {(*|/|%) unary} */
static Node *prod_expr(Parser *p) {
    Node *left = unary(p);
    for (;;) {
        int op = 0;
        if (is_sym(p, "*"))
            op = OP_MUL;
        else if (is_sym(p, "/"))
            op = OP_DIV;
        else if (is_sym(p, "%"))
            op = OP_MOD;
        else
            break;
        advance(p);
        Node *right = unary(p);
        left = node(binary_expr(op, left, right), left->start, right->end);
    }
    return left;
}

/* unary := - unary | atom */
static Node *unary(Parser *p) {
    int start = peek(p)->pos;
    if (accept_sym(p, "-")) {
        Node *inner = unary(p);
        return node(unary_expr(OP_NEG, inner), start, inner->end);
    }
    return atom(p);
}

static int agg_func(const char *w) {
    if (str_eq(w, "COUNT"))
        return AGG_COUNT;
    if (str_eq(w, "SUM"))
        return AGG_SUM;
    if (str_eq(w, "MIN"))
        return AGG_MIN;
    if (str_eq(w, "MAX"))
        return AGG_MAX;
    if (str_eq(w, "AVG"))
        return AGG_AVG;
    return 0;
}

/* colref := ident [. ident] */
static Node *colref(Parser *p) {
    int start = peek(p)->pos;
    char *first = expect_ident(p);
    if (accept_sym(p, ".")) {
        char *second = expect_ident(p);
        return node(col_expr(first, second), start, last_end(p));
    }
    return node(col_expr("", first), start, last_end(p));
}

/* atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr ) */
static Node *atom(Parser *p) {
    const Token *t = peek(p);
    if (t->kind == TNum) {
        advance(p);
        return node(num_expr(t->num), t->pos, t->end);
    }
    if (t->kind == TStr) {
        advance(p);
        return node(str_expr(t->word), t->pos, t->end);
    }
    if (t->kind == TIdent)
        return colref(p);
    if (t->kind == TKeyword && agg_func(t->word) != 0) {
        int f = agg_func(t->word);
        advance(p);
        expect_sym(p, "(");
        if (f == AGG_COUNT && accept_sym(p, "*")) {
            expect_sym(p, ")");
            return node(count_star_expr(), t->pos, last_end(p));
        }
        Node *arg = expr(p);
        expect_sym(p, ")");
        return node(agg_expr(f, arg), t->pos, last_end(p));
    }
    if (accept_sym(p, "(")) {
        Node *inner = expr(p);
        expect_sym(p, ")");
        return node(inner->e, t->pos, last_end(p));
    }
    fail(p);
    return empty_node();
}

/* ---- statements ---- */

static Item item(Parser *p) {
    int start = peek(p)->pos;
    Node *e = expr(p);
    int end = last_end(p);
    char *text = str_slice(p->src, start, end > start ? end : start);
    char *alias = "";
    if (accept_kw(p, "AS"))
        alias = expect_ident(p);
    Item it = {e, alias, text};
    return it;
}

/* oitem := (ident | ident.ident | int) [ASC | DESC] */
static OrderItem order_item(Parser *p) {
    OrderItem o = {"", 0, false};
    if (peek(p)->kind == TNum) {
        o.position = expect_int(p);
    } else {
        o.name = expect_ident(p);
        if (accept_sym(p, ".")) {
            char *second = expect_ident(p);
            o.name = str_fmt("%s.%s", o.name, second);
        }
    }
    if (accept_kw(p, "DESC"))
        o.desc = true;
    else
        accept_kw(p, "ASC");
    return o;
}

static Select *select_stmt(Parser *p) {
    Select *s = new_select();
    expect_kw(p, "SELECT");
    if (accept_sym(p, "*")) {
        s->star = true;
    } else {
        VEC_PUSH(&s->items, item(p));
        while (accept_sym(p, ","))
            VEC_PUSH(&s->items, item(p));
    }
    expect_kw(p, "FROM");
    s->table = expect_ident(p);
    while (accept_kw(p, "JOIN")) {
        char *name = expect_ident(p);
        expect_kw(p, "ON");
        Node *left = colref(p);
        expect_sym(p, "=");
        Node *right = colref(p);
        Node *cond = node(binary_expr(OP_EQ, left, right), left->start, right->end);
        VEC_PUSH(&s->joins, (Join){name, cond});
    }
    if (accept_kw(p, "WHERE")) {
        s->has_where = true;
        s->cond = expr(p);
    }
    if (accept_kw(p, "GROUP")) {
        expect_kw(p, "BY");
        VEC_PUSH(&s->group, colref(p));
        while (accept_sym(p, ","))
            VEC_PUSH(&s->group, colref(p));
    }
    if (accept_kw(p, "ORDER")) {
        expect_kw(p, "BY");
        VEC_PUSH(&s->order, order_item(p));
        while (accept_sym(p, ","))
            VEC_PUSH(&s->order, order_item(p));
    }
    if (accept_kw(p, "LIMIT")) {
        s->has_limit = true;
        s->limit = expect_int(p);
    }
    return s;
}

/* literal := int | -int | 'text' */
static Node *literal(Parser *p) {
    const Token *t = peek(p);
    if (t->kind == TStr) {
        advance(p);
        return node(str_expr(t->word), t->pos, t->end);
    }
    bool neg = false;
    if (accept_sym(p, "-"))
        neg = true;
    int64_t v = expect_int(p);
    if (neg)
        return node(num_expr(-v), t->pos, last_end(p));
    return node(num_expr(v), t->pos, last_end(p));
}

static Insert *insert_stmt(Parser *p) {
    expect_kw(p, "INSERT");
    expect_kw(p, "INTO");
    char *name = expect_ident(p);
    expect_kw(p, "VALUES");
    expect_sym(p, "(");
    Insert *ins = xcalloc(1, sizeof *ins);
    ins->table = name;
    VEC_PUSH(&ins->values, literal(p));
    while (accept_sym(p, ","))
        VEC_PUSH(&ins->values, literal(p));
    expect_sym(p, ")");
    return ins;
}

static Assign assign(Parser *p) {
    char *col = expect_ident(p);
    expect_sym(p, "=");
    Assign a = {col, expr(p)};
    return a;
}

static Update *update_stmt(Parser *p) {
    expect_kw(p, "UPDATE");
    char *name = expect_ident(p);
    expect_kw(p, "SET");
    Update *u = xcalloc(1, sizeof *u);
    u->table = name;
    VEC_PUSH(&u->sets, assign(p));
    while (accept_sym(p, ","))
        VEC_PUSH(&u->sets, assign(p));
    u->has_where = false;
    u->cond = empty_node();
    if (accept_kw(p, "WHERE")) {
        u->has_where = true;
        u->cond = expr(p);
    }
    return u;
}

static Delete *delete_stmt(Parser *p) {
    expect_kw(p, "DELETE");
    expect_kw(p, "FROM");
    char *name = expect_ident(p);
    Delete *d = xcalloc(1, sizeof *d);
    d->table = name;
    d->has_where = false;
    d->cond = empty_node();
    if (accept_kw(p, "WHERE")) {
        d->has_where = true;
        d->cond = expr(p);
    }
    return d;
}

static CreateIndex *create_index_stmt(Parser *p) {
    expect_kw(p, "CREATE");
    expect_kw(p, "INDEX");
    expect_kw(p, "ON");
    char *name = expect_ident(p);
    expect_sym(p, "(");
    char *col = expect_ident(p);
    expect_sym(p, ")");
    CreateIndex *c = xmalloc(sizeof *c);
    c->table = name;
    c->col = col;
    return c;
}

Parsed parse(const char *src) {
    Parser parser = {src, tokenize(src), 0, ""};
    Parser *p = &parser;
    Stmt stmt;
    stmt.kind = S_NONE;
    stmt.u.select = NULL;
    if (is_kw(p, "SELECT")) {
        stmt.kind = S_SELECT;
        stmt.u.select = select_stmt(p);
    } else if (accept_kw(p, "EXPLAIN")) {
        stmt.kind = S_EXPLAIN;
        stmt.u.select = select_stmt(p);
    } else if (is_kw(p, "INSERT")) {
        stmt.kind = S_INSERT;
        stmt.u.insert = insert_stmt(p);
    } else if (is_kw(p, "UPDATE")) {
        stmt.kind = S_UPDATE;
        stmt.u.update = update_stmt(p);
    } else if (is_kw(p, "DELETE")) {
        stmt.kind = S_DELETE;
        stmt.u.del = delete_stmt(p);
    } else if (is_kw(p, "CREATE")) {
        stmt.kind = S_INDEX;
        stmt.u.index = create_index_stmt(p);
    } else {
        fail(p);
    }
    accept_sym(p, ";");
    if (peek(p)->kind != TEnd)
        fail(p);
    /* the tree keeps the texts of the tokens; only the token array itself is dropped */
    VEC_FREE(&p->toks);
    Parsed r = {stmt, p->err};
    return r;
}
