// wcount: count words with one open-addressing hash table per OpenMP thread, merged at the end.
#include <omp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    const char *word; // points into the file buffer; NULL marks an empty slot
    int len;
    int64_t count;
} entry;

typedef struct {
    entry *slots;
    size_t cap, used;
} table;

static int is_space(char c) { return c == ' ' || c == '\n' || c == '\t' || c == '\r' || c == '\v' || c == '\f'; }

static uint64_t hash(const char *s, int len) {
    uint64_t h = 1469598103934665603u; // FNV-1a
    for (int i = 0; i < len; i++)
        h = (h ^ (unsigned char)s[i]) * 1099511628211u;
    return h;
}

static void add(table *t, const char *w, int len, int64_t n);

static void grow(table *t) {
    table old = *t;
    t->cap = old.cap ? old.cap * 2 : 1024;
    t->used = 0;
    t->slots = calloc(t->cap, sizeof(entry));
    for (size_t i = 0; i < old.cap; i++)
        if (old.slots[i].word)
            add(t, old.slots[i].word, old.slots[i].len, old.slots[i].count);
    free(old.slots);
}

static void add(table *t, const char *w, int len, int64_t n) {
    if ((t->used + 1) * 2 > t->cap)
        grow(t);
    size_t i = hash(w, len) & (t->cap - 1);
    while (t->slots[i].word) {
        entry *e = &t->slots[i];
        if (e->len == len && memcmp(e->word, w, len) == 0) {
            e->count += n;
            return;
        }
        i = (i + 1) & (t->cap - 1);
    }
    t->slots[i] = (entry){w, len, n};
    t->used++;
}

static int by_count(const void *a, const void *b) {
    const entry *x = a, *y = b;
    if (x->count != y->count)
        return x->count > y->count ? -1 : 1;
    int m = memcmp(x->word, y->word, x->len < y->len ? x->len : y->len);
    return m ? m : x->len - y->len;
}

int main(int argc, char **argv) {
    FILE *f = fopen(argv[1], "rb");
    if (!f) {
        perror(argv[1]);
        return 1;
    }
    fseek(f, 0, SEEK_END);
    size_t size = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *buf = malloc(size + 1);
    fread(buf, 1, size, f);
    fclose(f);

    int nt = omp_get_max_threads();
    table *tables = calloc(nt, sizeof(table));
    int64_t total = 0;
#pragma omp parallel reduction(+ : total)
    {
        // each thread takes a slice of the file; a word belongs to the slice where it starts
        int id = omp_get_thread_num(), parts = omp_get_num_threads();
        size_t lo = size * id / parts, hi = size * (id + 1) / parts;
        while (lo > 0 && lo < size && !is_space(buf[lo - 1]))
            lo++;
        table *t = &tables[id];
        size_t i = lo;
        while (i < hi) {
            while (i < hi && is_space(buf[i]))
                i++;
            if (i >= hi)
                break;
            size_t s = i;
            while (i < size && !is_space(buf[i]))
                i++;
            add(t, buf + s, (int)(i - s), 1);
            total++;
        }
    }

    table all = {0};
    for (int k = 0; k < nt; k++) {
        for (size_t i = 0; i < tables[k].cap; i++)
            if (tables[k].slots[i].word)
                add(&all, tables[k].slots[i].word, tables[k].slots[i].len, tables[k].slots[i].count);
        free(tables[k].slots);
    }
    entry *list = malloc((all.used + 1) * sizeof(entry));
    size_t m = 0;
    for (size_t i = 0; i < all.cap; i++)
        if (all.slots[i].word)
            list[m++] = all.slots[i];
    qsort(list, m, sizeof(entry), by_count);
    printf("words %lld distinct %zu\n", (long long)total, m);
    for (size_t i = 0; i < m && i < 10; i++)
        printf("%.*s %lld\n", list[i].len, list[i].word, (long long)list[i].count);
    return 0;
}
