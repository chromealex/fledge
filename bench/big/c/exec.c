#include "exec.h"

#include <string.h>

#include "parser.h"

static Result *new_result(void) {
    Result *r = xcalloc(1, sizeof *r);
    r->err = "";
    r->is_table = false;
    return r;
}

static Result *error_result(char *msg) {
    Result *r = new_result();
    r->err = msg;
    return r;
}

static Result *message(char *line) {
    Result *r = new_result();
    VEC_PUSH(&r->lines, line);
    return r;
}

int result_row_count(const Result *r) {
    return r->order.len;
}

void free_result(Result *r) {
    if (r->err[0] != '\0')
        free(r->err);
    for (int i = 0; i < r->lines.len; i++)
        free(r->lines.data[i]);
    VEC_FREE(&r->lines);
    VEC_FREE(&r->names);
    VEC_FREE(&r->is_text);
    for (int i = 0; i < r->ints.len; i++)
        VEC_FREE(&r->ints.data[i]);
    VEC_FREE(&r->ints);
    for (int i = 0; i < r->texts.len; i++)
        VEC_FREE(&r->texts.data[i]);
    VEC_FREE(&r->texts);
    VEC_FREE(&r->order);
    free(r);
}

/* ---- expressions ---- */

static int64_t flag(bool b) {
    return b ? 1 : 0;
}

static int64_t arith(int op, int64_t a, int64_t b) {
    switch (op) {
    case OP_ADD: return a + b;
    case OP_SUB: return a - b;
    case OP_MUL: return a * b;
    case OP_DIV:
        if (b == 0)
            return 0;
        return a / b;
    default:
        if (b == 0)
            return 0;
        return a % b;
    }
}

/* -1, 0 or 1 */
static int compare_long(int64_t a, int64_t b) {
    if (a < b)
        return -1;
    if (a > b)
        return 1;
    return 0;
}

static int compare_text(const char *a, const char *b) {
    int c = strcmp(a, b);
    if (c < 0)
        return -1;
    if (c > 0)
        return 1;
    return 0;
}

static int64_t test(int op, int c) {
    switch (op) {
    case OP_EQ: return flag(c == 0);
    case OP_NE: return flag(c != 0);
    case OP_LT: return flag(c < 0);
    case OP_LE: return flag(c <= 0);
    case OP_GT: return flag(c > 0);
    default: return flag(c >= 0);
    }
}

int64_t eval_int(const Code *c, const Ctx *x) {
    switch (c->kind) {
    case C_INT_LIT:
        return c->u.num;
    case C_INT_COL:
        if (x->base < 0)
            return 0;
        return x->tables[c->u.col.slot]->cols.data[c->u.col.col].ints.data[x->rows[x->base + c->u.col.slot]];
    case C_AGG_VAL:
        return x->aggs[x->agg_base + c->u.agg];
    case C_NEG:
        return -eval_int(c->u.op.a, x);
    case C_NOT:
        return flag(eval_int(c->u.op.a, x) == 0);
    case C_AND:
        return flag(eval_int(c->u.op.a, x) != 0 && eval_int(c->u.op.b, x) != 0);
    case C_OR:
        return flag(eval_int(c->u.op.a, x) != 0 || eval_int(c->u.op.b, x) != 0);
    case C_ARITH:
        return arith(c->u.op.op, eval_int(c->u.op.a, x), eval_int(c->u.op.b, x));
    case C_CMP_INT:
        return test(c->u.op.op, compare_long(eval_int(c->u.op.a, x), eval_int(c->u.op.b, x)));
    case C_CMP_TEXT:
        return test(c->u.op.op, compare_text(eval_text(c->u.op.a, x), eval_text(c->u.op.b, x)));
    case C_CONTAINS:
        return flag(str_contains(eval_text(c->u.op.a, x), eval_text(c->u.op.b, x)));
    case C_STARTS:
        return flag(str_starts(eval_text(c->u.op.a, x), eval_text(c->u.op.b, x)));
    default:
        return 0;
    }
}

const char *eval_text(const Code *c, const Ctx *x) {
    switch (c->kind) {
    case C_TEXT_LIT:
        return c->u.text;
    case C_TEXT_COL:
        if (x->base < 0)
            return "";
        return x->tables[c->u.col.slot]->cols.data[c->u.col.col].texts.data[x->rows[x->base + c->u.col.slot]];
    default:
        return "";
    }
}

/* ---- rows ---- */

/* rows of the first table: the rows of the chosen index key, or all live rows */
static IntVec candidates(const Query *q) {
    const Table *t = q->tables.data[0];
    if (!q->access.use_index)
        return live_rows(t);
    const Index *ix = t->indexes.data[q->access.index];
    if (q->access.is_text)
        return intvec_copy(rows_of_text(ix, q->access.key_text));
    return intvec_copy(rows_of_int(ix, q->access.key_int));
}

static Ctx new_ctx(const Query *q, const IntVec *rows) {
    Ctx x = {q->tables.data, rows->data, 0, NULL, 0};
    return x;
}

/* Extends every combination of width w by the matching rows of the joined table. */
static IntVec join(const Query *q, const IntVec *rows, int w, const JoinPlan *j) {
    const Table *t = q->tables.data[j->slot];
    Index *temp = build_index(t, j->col);
    const Index *ix = temp;
    if (j->index >= 0)
        ix = t->indexes.data[j->index];
    const Column *other = &q->tables.data[j->other_slot]->cols.data[j->other_col];
    IntVec out = {NULL, 0, 0};
    int n = rows->len / w;
    for (int c = 0; c < n; c++) {
        int base = c * w;
        int row = rows->data[base + j->other_slot];
        const IntVec *matches;
        if (j->is_text)
            matches = rows_of_text(ix, other->texts.data[row]);
        else
            matches = rows_of_int(ix, other->ints.data[row]);
        for (int k = 0; k < matches->len; k++) {
            for (int i = 0; i < w; i++)
                VEC_PUSH(&out, rows->data[base + i]);
            VEC_PUSH(&out, matches->data[k]);
        }
    }
    free_index(temp);
    return out;
}

/* Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE. */
static IntVec matching_rows(const Query *q) {
    IntVec rows = candidates(q);
    if (!q->has_filter)
        return rows;
    Ctx x = new_ctx(q, &rows);
    IntVec out = {NULL, 0, 0};
    for (int i = 0; i < rows.len; i++) {
        x.base = i;
        if (eval_int(q->filter, &x) != 0)
            VEC_PUSH(&out, rows.data[i]);
    }
    VEC_FREE(&rows);
    return out;
}

/* ---- SELECT ---- */

static void add_columns(const Query *q, Result *r) {
    r->is_table = true;
    for (int i = 0; i < q->outs.len; i++) {
        const OutCol *o = &q->outs.data[i];
        VEC_PUSH(&r->names, (char *)o->name);
        VEC_PUSH(&r->is_text, o->is_text);
        LongVec ints = {NULL, 0, 0};
        StrVec texts = {NULL, 0, 0};
        VEC_PUSH(&r->ints, ints);
        VEC_PUSH(&r->texts, texts);
    }
}

static void emit_row(const Query *q, Result *r, const Ctx *x) {
    for (int i = 0; i < q->outs.len; i++) {
        const OutCol *o = &q->outs.data[i];
        if (o->is_text)
            VEC_PUSH(&r->texts.data[i], (char *)eval_text(o->code, x));
        else
            VEC_PUSH(&r->ints.data[i], eval_int(o->code, x));
    }
}

/* the GROUP BY values of the current combination as one text, built in key */
static void group_key(const Query *q, const Ctx *x, StrBuf *key) {
    sb_clear(key);
    for (int i = 0; i < q->group.len; i++) {
        if (q->group_text.data[i]) {
            const char *s = eval_text(q->group.data[i], x);
            int n = (int)strlen(s);
            sb_add_long(key, n);
            sb_addc(key, ':');
            sb_addn(key, s, n);
            sb_addc(key, ';');
        } else {
            sb_add_long(key, eval_int(q->group.data[i], x));
            sb_addc(key, ';');
        }
    }
}

static void push_zeros(LongVec *v, int n) {
    for (int a = 0; a < n; a++)
        VEC_PUSH(v, 0);
}

/* Groups the combinations at bases and emits one output row per group; returns the number of groups. */
static int grouped(const Query *q, Result *r, Ctx *x, const IntVec *bases) {
    int na = q->aggs.len;
    IntVec firsts = {NULL, 0, 0};
    StrMap ids;
    strmap_init(&ids);
    LongVec cnt = {NULL, 0, 0};
    LongVec total = {NULL, 0, 0};
    LongVec low = {NULL, 0, 0};
    LongVec high = {NULL, 0, 0};
    StrBuf key;
    sb_init(&key);
    if (q->group.len == 0) {
        if (bases->len > 0)
            VEC_PUSH(&firsts, bases->data[0]);
        else
            VEC_PUSH(&firsts, -1);
        push_zeros(&cnt, na);
        push_zeros(&total, na);
        push_zeros(&low, na);
        push_zeros(&high, na);
    }
    for (int bi = 0; bi < bases->len; bi++) {
        int b = bases->data[bi];
        x->base = b;
        int g = 0;
        if (q->group.len > 0) {
            group_key(q, x, &key);
            MapVal *found = strmap_get(&ids, key.data);
            if (found) {
                g = (int)found->i;
            } else {
                g = firsts.len;
                strmap_put(&ids, key.data, (MapVal){.i = g});
                VEC_PUSH(&firsts, b);
                push_zeros(&cnt, na);
                push_zeros(&total, na);
                push_zeros(&low, na);
                push_zeros(&high, na);
            }
        }
        for (int a = 0; a < na; a++) {
            int at = g * na + a;
            const AggSpec *spec = &q->aggs.data[a];
            cnt.data[at] += 1;
            if (spec->func != AGG_COUNT) {
                int64_t v = eval_int(spec->arg, x);
                total.data[at] += v;
                if (cnt.data[at] == 1 || v < low.data[at])
                    low.data[at] = v;
                if (cnt.data[at] == 1 || v > high.data[at])
                    high.data[at] = v;
            }
        }
    }
    LongVec values = {NULL, 0, 0};
    for (int at = 0; at < cnt.len; at++) {
        int f = q->aggs.data[at % na].func;
        int64_t v = 0;
        if (f == AGG_COUNT)
            v = cnt.data[at];
        else if (f == AGG_SUM)
            v = total.data[at];
        else if (f == AGG_MIN)
            v = low.data[at];
        else if (f == AGG_MAX)
            v = high.data[at];
        else if (cnt.data[at] > 0)
            v = total.data[at] / cnt.data[at];
        VEC_PUSH(&values, v);
    }
    x->aggs = values.data;
    for (int g = 0; g < firsts.len; g++) {
        x->base = firsts.data[g];
        x->agg_base = g * na;
        emit_row(q, r, x);
    }
    int n = firsts.len;
    x->aggs = NULL;
    VEC_FREE(&values);
    VEC_FREE(&firsts);
    strmap_free(&ids);
    VEC_FREE(&cnt);
    VEC_FREE(&total);
    VEC_FREE(&low);
    VEC_FREE(&high);
    free(key.data);
    return n;
}

typedef struct {
    const Result *r;
    const SortKeyVec *keys;
} SortCtx;

/* true when output row a comes before row b */
static bool before(const void *pa, const void *pb, void *ctx) {
    const SortCtx *s = ctx;
    const Result *r = s->r;
    int a = *(const int *)pa;
    int b = *(const int *)pb;
    for (int i = 0; i < s->keys->len; i++) {
        const SortKey *k = &s->keys->data[i];
        int c;
        if (r->is_text.data[k->col])
            c = compare_text(r->texts.data[k->col].data[a], r->texts.data[k->col].data[b]);
        else
            c = compare_long(r->ints.data[k->col].data[a], r->ints.data[k->col].data[b]);
        if (c != 0) {
            if (k->desc)
                return c > 0;
            return c < 0;
        }
    }
    return false;
}

Result *run_select(const Query *q) {
    Result *r = new_result();
    add_columns(q, r);
    IntVec rows = candidates(q);
    int w = 1;
    for (int i = 0; i < q->joins.len; i++) {
        IntVec joined = join(q, &rows, w, &q->joins.data[i]);
        VEC_FREE(&rows);
        rows = joined;
        w += 1;
    }
    Ctx x = new_ctx(q, &rows);
    IntVec bases = {NULL, 0, 0};
    for (int c = 0; c < rows.len / w; c++) {
        x.base = c * w;
        if (!q->has_filter || eval_int(q->filter, &x) != 0)
            VEC_PUSH(&bases, c * w);
    }
    int n = 0;
    if (q->grouped) {
        n = grouped(q, r, &x, &bases);
    } else {
        for (int i = 0; i < bases.len; i++) {
            x.base = bases.data[i];
            emit_row(q, r, &x);
        }
        n = bases.len;
    }
    VEC_FREE(&bases);
    VEC_FREE(&rows);
    IntVec order = intvec_range(0, n);
    if (q->keys.len > 0) {
        SortCtx s = {r, &q->keys};
        merge_sort(order.data, (size_t)order.len, sizeof(int), before, &s);
    }
    if (q->has_limit && (int64_t)n > q->limit) {
        IntVec kept = {NULL, 0, 0};
        for (int i = 0; i < (int)q->limit; i++)
            VEC_PUSH(&kept, order.data[i]);
        VEC_FREE(&order);
        r->order = kept;
    } else {
        r->order = order;
    }
    return r;
}

/* ---- changes ---- */

static Result *insert(Db *db, const Insert *ins, const char *src) {
    int at = find_table(db, ins->table);
    if (at < 0)
        return error_result(str_fmt("unknown table %s", ins->table));
    Table *t = db->tables.data[at];
    int n = t->cols.len;
    if (ins->values.len != n)
        return error_result(str_dup("wrong number of values"));
    int64_t *ints = xcalloc((size_t)n, sizeof *ints);
    char **texts = xcalloc((size_t)n, sizeof *texts);
    for (int i = 0; i < n; i++) {
        texts[i] = "";
        const Node *v = ins->values.data[i];
        bool ok = false;
        if (v->e.kind == E_NUM) {
            ok = !t->cols.data[i].is_text;
            ints[i] = v->e.u.num;
        } else if (v->e.kind == E_STR) {
            ok = t->cols.data[i].is_text;
            texts[i] = v->e.u.str;
        }
        if (!ok) {
            char *text = str_slice(src, v->start, v->end);
            Result *r = error_result(str_fmt("type mismatch in %s", text));
            free(text);
            free(ints);
            free(texts);
            return r;
        }
    }
    add_row(t, ints, texts);
    free(ints);
    free(texts);
    return message(str_dup("(1 rows inserted)"));
}

static Result *update(const Query *q) {
    Table *t = q->tables.data[0];
    IntVec rows = matching_rows(q);
    IntVec one = {NULL, 0, 0};
    VEC_PUSH(&one, 0);
    Ctx x = new_ctx(q, &one);
    int ns = q->outs.len;
    int64_t *ints = xcalloc((size_t)ns, sizeof *ints);
    const char **texts = xcalloc((size_t)ns, sizeof *texts);
    for (int k = 0; k < rows.len; k++) {
        int row = rows.data[k];
        one.data[0] = row;
        x.base = 0;
        for (int i = 0; i < ns; i++) {
            if (q->outs.data[i].is_text)
                texts[i] = eval_text(q->outs.data[i].code, &x);
            else
                ints[i] = eval_int(q->outs.data[i].code, &x);
        }
        for (int i = 0; i < ns; i++) {
            if (q->outs.data[i].is_text)
                set_text(t, row, q->set_cols.data[i], (char *)texts[i]);
            else
                set_int(t, row, q->set_cols.data[i], ints[i]);
        }
    }
    Result *r = message(str_fmt("(%d rows updated)", rows.len));
    free(ints);
    free(texts);
    VEC_FREE(&one);
    VEC_FREE(&rows);
    return r;
}

static Result *delete_rows(const Query *q) {
    Table *t = q->tables.data[0];
    IntVec rows = matching_rows(q);
    for (int k = 0; k < rows.len; k++)
        delete_row(t, rows.data[k]);
    Result *r = message(str_fmt("(%d rows deleted)", rows.len));
    VEC_FREE(&rows);
    return r;
}

static Result *create_index_result(Db *db, const CreateIndex *c) {
    int at = find_table(db, c->table);
    if (at < 0)
        return error_result(str_fmt("unknown table %s", c->table));
    Table *t = db->tables.data[at];
    int col = col_index(t, c->col);
    if (col < 0)
        return error_result(str_fmt("unknown column %s", c->col));
    if (!create_index(t, col))
        return error_result(str_dup("duplicate index"));
    return message(str_dup("(index created)"));
}

Result *execute(Db *db, const char *src) {
    Parsed parsed = parse(src);
    if (parsed.err[0] != '\0')
        return error_result(parsed.err);
    switch (parsed.stmt.kind) {
    case S_SELECT: {
        Query *q = plan_select(db, parsed.stmt.u.select, src);
        if (q->err[0] != '\0')
            return error_result(q->err);
        return run_select(q);
    }
    case S_EXPLAIN: {
        Query *q = plan_select(db, parsed.stmt.u.select, src);
        if (q->err[0] != '\0')
            return error_result(q->err);
        Result *r = new_result();
        r->lines = explain(q);
        return r;
    }
    case S_INSERT:
        return insert(db, parsed.stmt.u.insert, src);
    case S_UPDATE: {
        Query *q = plan_update(db, parsed.stmt.u.update, src);
        if (q->err[0] != '\0')
            return error_result(q->err);
        return update(q);
    }
    case S_DELETE: {
        Query *q = plan_delete(db, parsed.stmt.u.del, src);
        if (q->err[0] != '\0')
            return error_result(q->err);
        return delete_rows(q);
    }
    case S_INDEX:
        return create_index_result(db, parsed.stmt.u.index);
    case S_NONE:
        break;
    }
    return error_result(str_dup("empty statement"));
}
