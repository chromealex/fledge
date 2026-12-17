#include "data.h"

#include <string.h>

/* ---- random numbers and words ---- */

/* a generator with the fixed start state of the benchmark */
Rng *new_rng(void) {
    Rng *r = xmalloc(sizeof *r);
    r->state = 12345;
    r->syllables = str_split("ka lo mi ra to ne su vi de po ri an el or us ix", " ");
    return r;
}

/* next raw value, 0 .. 2^31-1 */
int64_t rng_next(Rng *r) {
    r->state = (r->state * 1103515245 + 12345) % 2147483648LL;
    return r->state;
}

/* a value in 0 .. n-1 */
int rng_rand(Rng *r, int n) {
    return (int)(rng_next(r) / 256 % (int64_t)n);
}

/* k random syllables, the first letter in upper case; appended to b */
static void word(Rng *r, int k, StrBuf *b) {
    int start = b->len;
    for (int i = 0; i < k; i++)
        sb_add(b, r->syllables.data[rng_rand(r, 16)]);
    char *first = &b->data[start];
    if (*first >= 'a' && *first <= 'z')
        *first = (char)(*first - 'a' + 'A');
}

/* one item of a list of choices */
static const char *pick(Rng *r, const char *const *choices, int n) {
    return choices[rng_rand(r, n)];
}

/* ---- generation ---- */
enum { N_CITIES = 40, N_CUSTOMERS = 30000, N_PRODUCTS = 3000, N_ORDERS = 300000 };

static const char *const regions[] = {"north", "south", "east", "west", "center"};
static const char *const tiers[] = {"bronze", "silver", "gold", "platinum"};
static const char *const categories[] = {"books", "games", "garden", "tools", "music", "food",
                                         "toys",  "sport", "home",   "office", "pets", "beauty"};
static const char *const statuses[] = {"new", "paid", "shipped", "returned"};

#define COUNT_OF(a) ((int)(sizeof(a) / sizeof((a)[0])))

static char *gen_cities(Rng *r) {
    StrBuf out, name;
    sb_init(&out);
    sb_init(&name);
    sb_add(&out, "id:int,name:text,region:text,pop:int\n");
    for (int i = 1; i < N_CITIES + 1; i++) {
        sb_clear(&name);
        word(r, 2 + rng_rand(r, 2), &name);
        const char *region = pick(r, regions, COUNT_OF(regions));
        int pop = 1000 + rng_rand(r, 900000);
        sb_add_long(&out, i);
        sb_addc(&out, ',');
        sb_add(&out, name.data);
        sb_addc(&out, ',');
        sb_add(&out, region);
        sb_addc(&out, ',');
        sb_add_long(&out, pop);
        sb_addc(&out, '\n');
    }
    free(name.data);
    return out.data;
}

static char *gen_customers(Rng *r) {
    StrBuf out, first, last;
    sb_init(&out);
    sb_init(&first);
    sb_init(&last);
    sb_add(&out, "id:int,name:text,city:int,age:int,tier:text\n");
    for (int i = 1; i < N_CUSTOMERS + 1; i++) {
        sb_clear(&first);
        sb_clear(&last);
        word(r, 2, &first);
        word(r, 3, &last);
        int city = 1 + rng_rand(r, N_CITIES);
        int age = 18 + rng_rand(r, 60);
        const char *t = pick(r, tiers, COUNT_OF(tiers));
        sb_add_long(&out, i);
        sb_addc(&out, ',');
        sb_add(&out, first.data);
        sb_addc(&out, ' ');
        sb_add(&out, last.data);
        sb_addc(&out, ',');
        sb_add_long(&out, city);
        sb_addc(&out, ',');
        sb_add_long(&out, age);
        sb_addc(&out, ',');
        sb_add(&out, t);
        sb_addc(&out, '\n');
    }
    free(first.data);
    free(last.data);
    return out.data;
}

static char *gen_products(Rng *r) {
    StrBuf out, name;
    sb_init(&out);
    sb_init(&name);
    sb_add(&out, "id:int,name:text,category:text,price:int,stock:int\n");
    for (int i = 1; i < N_PRODUCTS + 1; i++) {
        sb_clear(&name);
        word(r, 3, &name);
        const char *cat = pick(r, categories, COUNT_OF(categories));
        int price = 100 + rng_rand(r, 50000);
        int stock = rng_rand(r, 1000);
        sb_add_long(&out, i);
        sb_addc(&out, ',');
        sb_add(&out, name.data);
        sb_addc(&out, ',');
        sb_add(&out, cat);
        sb_addc(&out, ',');
        sb_add_long(&out, price);
        sb_addc(&out, ',');
        sb_add_long(&out, stock);
        sb_addc(&out, '\n');
    }
    free(name.data);
    return out.data;
}

static char *gen_orders(Rng *r) {
    StrBuf out;
    sb_init(&out);
    sb_add(&out, "id:int,cust:int,product:int,qty:int,day:int,status:text\n");
    for (int i = 1; i < N_ORDERS + 1; i++) {
        int cust = 1 + rng_rand(r, N_CUSTOMERS);
        int product = 1 + rng_rand(r, N_PRODUCTS);
        int qty = 1 + rng_rand(r, 10);
        int day = rng_rand(r, 365);
        const char *status = pick(r, statuses, COUNT_OF(statuses));
        sb_add_long(&out, i);
        sb_addc(&out, ',');
        sb_add_long(&out, cust);
        sb_addc(&out, ',');
        sb_add_long(&out, product);
        sb_addc(&out, ',');
        sb_add_long(&out, qty);
        sb_addc(&out, ',');
        sb_add_long(&out, day);
        sb_addc(&out, ',');
        sb_add(&out, status);
        sb_addc(&out, '\n');
    }
    return out.data;
}

/* all four CSV texts, generated in the fixed order cities, customers, products, orders */
Dataset generate(void) {
    Rng *r = new_rng();
    Dataset d;
    d.cities = gen_cities(r);
    d.customers = gen_customers(r);
    d.products = gen_products(r);
    d.orders = gen_orders(r);
    for (int i = 0; i < r->syllables.len; i++)
        free(r->syllables.data[i]);
    VEC_FREE(&r->syllables);
    free(r);
    return d;
}

/* ---- CSV loading: the first line is the schema "name:type,...", type int or text ---- */

/* parses a decimal integer with an optional leading minus sign */
int64_t parse_long(const char *s) {
    bool neg = false;
    int i = 0;
    if (s[0] == '-') {
        neg = true;
        i = 1;
    }
    int64_t v = 0;
    while (s[i] != '\0') {
        v = v * 10 + (int64_t)(s[i] - '0');
        i += 1;
    }
    if (neg)
        return -v;
    return v;
}

/* Creates a table from CSV text. Empty lines are skipped. */
Table *load(const char *name, char *text) {
    Table *t = new_table(name);
    StrVec lines = {NULL, 0, 0};
    StrVec fields = {NULL, 0, 0};
    str_split_inplace(text, '\n', &lines);
    StrVec parts = str_split(lines.data[0], ",");
    for (int p = 0; p < parts.len; p++) {
        StrVec nt = str_split(parts.data[p], ":");
        add_column(t, nt.data[0], str_eq(nt.data[1], "text"));
        for (int k = 0; k < nt.len; k++)
            free(nt.data[k]);
        VEC_FREE(&nt);
        free(parts.data[p]);
    }
    VEC_FREE(&parts);
    int n = t->cols.len;
    int64_t *ints = xcalloc((size_t)n, sizeof *ints);
    char **texts = xcalloc((size_t)n, sizeof *texts);
    for (int li = 1; li < lines.len; li++) {
        char *line = lines.data[li];
        if (line[0] == '\0')
            continue;
        str_split_inplace(line, ',', &fields);
        for (int i = 0; i < n; i++) {
            if (t->cols.data[i].is_text)
                texts[i] = fields.data[i];
            else
                ints[i] = parse_long(fields.data[i]);
        }
        add_row(t, ints, texts);
    }
    free(ints);
    free(texts);
    VEC_FREE(&lines);
    VEC_FREE(&fields);
    return t;
}
