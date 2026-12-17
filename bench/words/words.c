#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const char *s; size_t len; int64_t n; } Entry;
typedef struct { Entry *slots; size_t cap, len; } Map;

static uint64_t hash(const char *s, size_t n) {
    uint64_t h = 14695981039346656037u;
    for (size_t i = 0; i < n; i++) h = (h ^ (unsigned char)s[i]) * 1099511628211u;
    return h ^ h >> 32;
}
static Entry *find(Map *m, const char *s, size_t n) {
    size_t i = hash(s, n) & (m->cap - 1);
    while (m->slots[i].s && (m->slots[i].len != n || memcmp(m->slots[i].s, s, n) != 0)) i = (i + 1) & (m->cap - 1);
    return &m->slots[i];
}
static void add(Map *m, const char *s, size_t n) {
    if (2 * m->len >= m->cap) {
        Map old = *m;
        m->cap = old.cap ? old.cap * 2 : 16;
        m->slots = calloc(m->cap, sizeof(Entry));
        for (size_t i = 0; i < old.cap; i++)
            if (old.slots[i].s) *find(m, old.slots[i].s, old.slots[i].len) = old.slots[i];
        free(old.slots);
    }
    Entry *e = find(m, s, n);
    if (!e->s) { e->s = s; e->len = n; m->len++; }
    e->n++;
}
static int by_count(const void *x, const void *y) {
    const Entry *a = x, *b = y;
    if (a->n != b->n) return a->n < b->n ? 1 : -1;
    int c = memcmp(a->s, b->s, a->len < b->len ? a->len : b->len);
    return c ? c : (a->len > b->len) - (a->len < b->len);
}

int main(void) {
    size_t len = 0, cap = 1 << 16;
    char *text = malloc(cap);
    int64_t x = 42;
    for (int i = 0; i < 3000000; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        int64_t n = (x / 64 % 300) * (x / 65536 % 300);
        if (cap - len < 16) text = realloc(text, cap *= 2);
        if (i) text[len++] = ' ';
        do { text[len++] = (char)('a' + n % 26); n /= 26; } while (n);
    }

    Map counts = {0};
    for (const char *p = text, *end = text + len;;) {
        const char *e = memchr(p, ' ', (size_t)(end - p));
        add(&counts, p, (size_t)((e ? e : end) - p));
        if (!e) break;
        p = e + 1;
    }
    size_t k = 0;
    for (size_t i = 0; i < counts.cap; i++)
        if (counts.slots[i].s) counts.slots[k++] = counts.slots[i];
    qsort(counts.slots, k, sizeof(Entry), by_count);
    printf("%zu\n", k);
    for (int i = 0; i < 10; i++) printf("%.*s %lld\n", (int)counts.slots[i].len, counts.slots[i].s, (long long)counts.slots[i].n);
}
