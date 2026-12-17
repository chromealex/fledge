#include "table.h"

#include <string.h>

Db *new_db(void) {
    Db *db = xcalloc(1, sizeof *db);
    return db;
}

Table *new_table(const char *name) {
    Table *t = xcalloc(1, sizeof *t);
    t->name = str_dup(name);
    return t;
}

void add_column(Table *t, const char *name, bool is_text) {
    Column c;
    memset(&c, 0, sizeof c);
    c.name = str_dup(name);
    c.is_text = is_text;
    VEC_PUSH(&t->cols, c);
}

/* position of a table in the database, or -1 */
int find_table(const Db *db, const char *name) {
    for (int i = 0; i < db->tables.len; i++)
        if (str_eq(db->tables.data[i]->name, name))
            return i;
    return -1;
}

/* position of a column, or -1 */
int col_index(const Table *t, const char *name) {
    for (int i = 0; i < t->cols.len; i++)
        if (str_eq(t->cols.data[i].name, name))
            return i;
    return -1;
}

int row_count(const Table *t) {
    return t->dead.len;
}

bool is_live(const Table *t, int row) {
    return !t->dead.data[row];
}

int64_t get_int(const Table *t, int row, int col) {
    return t->cols.data[col].ints.data[row];
}

const char *get_text(const Table *t, int row, int col) {
    return t->cols.data[col].texts.data[row];
}

/* all live row numbers, ascending */
IntVec live_rows(const Table *t) {
    IntVec rows = {NULL, 0, 0};
    for (int r = 0; r < t->dead.len; r++)
        if (!t->dead.data[r])
            VEC_PUSH(&rows, r);
    return rows;
}

static void index_add(const Table *t, Index *ix, int row);
static void index_remove(const Table *t, Index *ix, int row);

/* Appends a row. ints[i] is used for integer columns, texts[i] for text columns. */
int add_row(Table *t, const int64_t *ints, char *const *texts) {
    int row = t->dead.len;
    for (int i = 0; i < t->cols.len; i++) {
        Column *c = &t->cols.data[i];
        if (c->is_text)
            VEC_PUSH(&c->texts, texts[i]);
        else
            VEC_PUSH(&c->ints, ints[i]);
    }
    VEC_PUSH(&t->dead, false);
    t->live += 1;
    for (int i = 0; i < t->indexes.len; i++)
        index_add(t, t->indexes.data[i], row);
    return row;
}

/* ---- sorted row lists ---- */

/* first position in the ascending list whose value is >= row */
static int lower_bound(const IntVec *list, int row) {
    int lo = 0;
    int hi = list->len;
    while (lo < hi) {
        int mid = (lo + hi) / 2;
        if (list->data[mid] < row)
            lo = mid + 1;
        else
            hi = mid;
    }
    return lo;
}

static void insert_sorted(IntVec *list, int row) {
    int n = list->len;
    if (n == 0 || list->data[n - 1] < row) {
        VEC_PUSH(list, row);
        return;
    }
    int at = lower_bound(list, row);
    VEC_PUSH(list, list->data[n - 1]);
    int i = n - 1;
    while (i > at) {
        list->data[i] = list->data[i - 1];
        i -= 1;
    }
    list->data[at] = row;
}

/* removes row from the list; returns the new length */
static int remove_sorted(IntVec *list, int row) {
    int at = lower_bound(list, row);
    if (at >= list->len || list->data[at] != row)
        return list->len;
    for (int i = at; i < list->len - 1; i++)
        list->data[i] = list->data[i + 1];
    list->len -= 1;
    return list->len;
}

/* ---- indexes ---- */

/* position of the index on a column in t->indexes, or -1 */
int find_index(const Table *t, int col) {
    for (int i = 0; i < t->indexes.len; i++)
        if (t->indexes.data[i]->col == col)
            return i;
    return -1;
}

static IntVec *new_row_list(int row) {
    IntVec *list = xcalloc(1, sizeof *list);
    VEC_PUSH(list, row);
    return list;
}

static void free_row_list(IntVec *list) {
    VEC_FREE(list);
    free(list);
}

static void index_add(const Table *t, Index *ix, int row) {
    const Column *c = &t->cols.data[ix->col];
    if (ix->is_text) {
        const char *k = c->texts.data[row];
        MapVal *v = strmap_get(&ix->by_text, k);
        if (v)
            insert_sorted(v->p, row);
        else
            strmap_put(&ix->by_text, k, (MapVal){.p = new_row_list(row)});
    } else {
        int64_t k = c->ints.data[row];
        MapVal *v = intmap_get(&ix->by_int, k);
        if (v)
            insert_sorted(v->p, row);
        else
            intmap_put(&ix->by_int, k, (MapVal){.p = new_row_list(row)});
    }
}

static void index_remove(const Table *t, Index *ix, int row) {
    const Column *c = &t->cols.data[ix->col];
    if (ix->is_text) {
        const char *k = c->texts.data[row];
        MapVal *v = strmap_get(&ix->by_text, k);
        if (v && remove_sorted(v->p, row) == 0) {
            free_row_list(v->p);
            strmap_remove(&ix->by_text, k);
        }
    } else {
        int64_t k = c->ints.data[row];
        MapVal *v = intmap_get(&ix->by_int, k);
        if (v && remove_sorted(v->p, row) == 0) {
            free_row_list(v->p);
            intmap_remove(&ix->by_int, k);
        }
    }
}

/* An index over the live rows of a column. Also used as the temporary hash table of a join. */
Index *build_index(const Table *t, int col) {
    Index *ix = xcalloc(1, sizeof *ix);
    ix->col = col;
    ix->is_text = t->cols.data[col].is_text;
    intmap_init(&ix->by_int);
    strmap_init(&ix->by_text);
    for (int r = 0; r < t->dead.len; r++)
        if (!t->dead.data[r])
            index_add(t, ix, r);
    return ix;
}

void free_index(Index *ix) {
    for (int e = 0; e < ix->by_int.len; e++)
        if (ix->by_int.entries[e].live)
            free_row_list(ix->by_int.entries[e].val.p);
    for (int e = 0; e < ix->by_text.len; e++)
        if (ix->by_text.entries[e].live)
            free_row_list(ix->by_text.entries[e].val.p);
    intmap_free(&ix->by_int);
    strmap_free(&ix->by_text);
    free(ix);
}

/* Creates an index on a column; false if the column already has one. */
bool create_index(Table *t, int col) {
    if (find_index(t, col) >= 0)
        return false;
    VEC_PUSH(&t->indexes, build_index(t, col));
    return true;
}

static const IntVec no_rows = {NULL, 0, 0};

/* The rows of an integer key; an empty list if there are none. Callers must not change the list. */
const IntVec *rows_of_int(const Index *ix, int64_t key) {
    MapVal *v = intmap_get(&ix->by_int, key);
    if (v)
        return v->p;
    return &no_rows;
}

const IntVec *rows_of_text(const Index *ix, const char *key) {
    MapVal *v = strmap_get(&ix->by_text, key);
    if (v)
        return v->p;
    return &no_rows;
}

/* ---- changes ---- */

void set_int(Table *t, int row, int col, int64_t v) {
    Column *c = &t->cols.data[col];
    if (c->ints.data[row] == v)
        return;
    int at = find_index(t, col);
    if (at >= 0)
        index_remove(t, t->indexes.data[at], row);
    c->ints.data[row] = v;
    if (at >= 0)
        index_add(t, t->indexes.data[at], row);
}

void set_text(Table *t, int row, int col, char *v) {
    Column *c = &t->cols.data[col];
    if (str_eq(c->texts.data[row], v))
        return;
    int at = find_index(t, col);
    if (at >= 0)
        index_remove(t, t->indexes.data[at], row);
    c->texts.data[row] = v;
    if (at >= 0)
        index_add(t, t->indexes.data[at], row);
}

/* Marks a row dead and takes it out of every index. */
void delete_row(Table *t, int row) {
    if (t->dead.data[row])
        return;
    for (int i = 0; i < t->indexes.len; i++)
        index_remove(t, t->indexes.data[i], row);
    t->dead.data[row] = true;
    t->live -= 1;
}
