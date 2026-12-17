#include "report.h"

#include <stdio.h>
#include <string.h>

enum { MAX_SHOWN = 20 };

static void rtrim(StrBuf *b) {
    int n = b->len;
    while (n > 0 && b->data[n - 1] == ' ')
        n -= 1;
    b->len = n;
    b->data[n] = '\0';
}

void pad_right(StrBuf *out, const char *s, int w) {
    int n = (int)strlen(s);
    sb_addn(out, s, n);
    sb_fill(out, ' ', w - n);
}

void pad_left(StrBuf *out, const char *s, int w) {
    int n = (int)strlen(s);
    sb_fill(out, ' ', w - n);
    sb_addn(out, s, n);
}

/* text of a cell of the result: column c of stored row r; numbers are written to buf */
static const char *cell(const Result *res, int c, int r, char *buf, size_t size) {
    if (res->is_text.data[c])
        return res->texts.data[c].data[r];
    snprintf(buf, size, "%lld", (long long)res->ints.data[c].data[r]);
    return buf;
}

StrVec format_result(const Result *res) {
    StrVec lines = {NULL, 0, 0};
    if (res->err[0] != '\0') {
        VEC_PUSH(&lines, str_fmt("error: %s", res->err));
        return lines;
    }
    if (!res->is_table) {
        for (int i = 0; i < res->lines.len; i++)
            VEC_PUSH(&lines, str_dup(res->lines.data[i]));
        return lines;
    }
    char buf[32];
    int n = res->order.len;
    int shown = n < MAX_SHOWN ? n : MAX_SHOWN;
    int nc = res->names.len;
    int *widths = xcalloc((size_t)nc, sizeof *widths);
    for (int c = 0; c < nc; c++) {
        int w = (int)strlen(res->names.data[c]);
        for (int i = 0; i < shown; i++) {
            int len = (int)strlen(cell(res, c, res->order.data[i], buf, sizeof buf));
            if (len > w)
                w = len;
        }
        widths[c] = w;
    }
    StrBuf head, rule;
    sb_init(&head);
    sb_init(&rule);
    for (int c = 0; c < nc; c++) {
        if (c > 0) {
            sb_add(&head, " | ");
            sb_add(&rule, "-+-");
        }
        pad_right(&head, res->names.data[c], widths[c]);
        sb_fill(&rule, '-', widths[c]);
    }
    rtrim(&head);
    VEC_PUSH(&lines, sb_take(&head));
    VEC_PUSH(&lines, sb_take(&rule));
    StrBuf cells;
    sb_init(&cells);
    for (int i = 0; i < shown; i++) {
        for (int c = 0; c < nc; c++) {
            if (c > 0)
                sb_add(&cells, " | ");
            const char *s = cell(res, c, res->order.data[i], buf, sizeof buf);
            if (res->is_text.data[c])
                pad_right(&cells, s, widths[c]);
            else
                pad_left(&cells, s, widths[c]);
        }
        rtrim(&cells);
        VEC_PUSH(&lines, sb_take(&cells));
    }
    if (n > MAX_SHOWN)
        VEC_PUSH(&lines, str_dup("..."));
    VEC_PUSH(&lines, str_fmt("(%d rows)", n));
    free(widths);
    free(head.data);
    free(rule.data);
    free(cells.data);
    return lines;
}

char *dollars(int64_t cents) {
    const char *sign = "";
    int64_t v = cents;
    if (v < 0) {
        sign = "-";
        v = -v;
    }
    int64_t frac = v % 100;
    return str_fmt("%s%lld.%s%lld", sign, (long long)(v / 100), frac < 10 ? "0" : "", (long long)frac);
}

static const Table *table_named(const Db *db, const char *name) {
    return db->tables.data[find_table(db, name)];
}

StrVec region_report(const Db *db) {
    static const char *const regions[] = {"north", "south", "east", "west", "center"};
    enum { N_REGIONS = 5 };
    const Table *cities = table_named(db, "cities");
    const Table *customers = table_named(db, "customers");
    const Table *products = table_named(db, "products");
    const Table *orders = table_named(db, "orders");

    /* city id -> region number */
    IntMap city_region;
    intmap_init(&city_region);
    int c_id = col_index(cities, "id");
    int c_region = col_index(cities, "region");
    IntVec rows = live_rows(cities);
    for (int k = 0; k < rows.len; k++) {
        int r = rows.data[k];
        const char *name = get_text(cities, r, c_region);
        for (int i = 0; i < N_REGIONS; i++)
            if (str_eq(regions[i], name))
                intmap_put(&city_region, get_int(cities, r, c_id), (MapVal){.i = i});
    }
    VEC_FREE(&rows);

    /* customer id -> region number, and customers per region */
    IntMap cust_region;
    intmap_init(&cust_region);
    int counts[N_REGIONS] = {0};
    int k_id = col_index(customers, "id");
    int k_city = col_index(customers, "city");
    rows = live_rows(customers);
    for (int k = 0; k < rows.len; k++) {
        int r = rows.data[k];
        int64_t city = get_int(customers, r, k_city);
        MapVal *reg = intmap_get(&city_region, city);
        if (reg) {
            intmap_put(&cust_region, get_int(customers, r, k_id), *reg);
            counts[reg->i] += 1;
        }
    }
    VEC_FREE(&rows);

    /* product id -> price */
    IntMap price;
    intmap_init(&price);
    int p_id = col_index(products, "id");
    int p_price = col_index(products, "price");
    rows = live_rows(products);
    for (int k = 0; k < rows.len; k++) {
        int r = rows.data[k];
        intmap_put(&price, get_int(products, r, p_id), (MapVal){.i = get_int(products, r, p_price)});
    }
    VEC_FREE(&rows);

    int64_t revenue[N_REGIONS] = {0};
    int o_cust = col_index(orders, "cust");
    int o_product = col_index(orders, "product");
    int o_qty = col_index(orders, "qty");
    int o_status = col_index(orders, "status");
    rows = live_rows(orders);
    for (int k = 0; k < rows.len; k++) {
        int r = rows.data[k];
        if (str_eq(get_text(orders, r, o_status), "returned"))
            continue;
        int64_t cust = get_int(orders, r, o_cust);
        int64_t product = get_int(orders, r, o_product);
        MapVal *reg = intmap_get(&cust_region, cust);
        MapVal *p = intmap_get(&price, product);
        if (reg && p)
            revenue[reg->i] += p->i * get_int(orders, r, o_qty);
    }
    VEC_FREE(&rows);
    intmap_free(&city_region);
    intmap_free(&cust_region);
    intmap_free(&price);

    StrVec lines = {NULL, 0, 0};
    VEC_PUSH(&lines, str_dup("== report"));
    for (int i = 0; i < N_REGIONS; i++) {
        char *d = dollars(revenue[i]);
        VEC_PUSH(&lines, str_fmt("%s: customers=%d revenue=%s", regions[i], counts[i], d));
        free(d);
    }
    return lines;
}
