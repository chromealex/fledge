#include "util.h"

#include <stdarg.h>
#include <stdio.h>
#include <string.h>

/* ---- memory ---- */

void *xmalloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) {
        fputs("out of memory\n", stderr);
        exit(1);
    }
    return p;
}

void *xcalloc(size_t count, size_t size) {
    void *p = calloc(count ? count : 1, size ? size : 1);
    if (!p) {
        fputs("out of memory\n", stderr);
        exit(1);
    }
    return p;
}

void *xrealloc(void *p, size_t n) {
    void *q = realloc(p, n ? n : 1);
    if (!q) {
        fputs("out of memory\n", stderr);
        exit(1);
    }
    return q;
}

void *vec_grow(void *data, int *cap, size_t elem) {
    int n = *cap < 4 ? 4 : *cap * 2;
    *cap = n;
    return xrealloc(data, (size_t)n * elem);
}

IntVec intvec_copy(const IntVec *v) {
    IntVec c = {NULL, 0, 0};
    if (v->len > 0) {
        c.data = xmalloc((size_t)v->len * sizeof(int));
        memcpy(c.data, v->data, (size_t)v->len * sizeof(int));
        c.len = v->len;
        c.cap = v->len;
    }
    return c;
}

IntVec intvec_range(int a, int b) {
    IntVec v = {NULL, 0, 0};
    if (b > a) {
        v.data = xmalloc((size_t)(b - a) * sizeof(int));
        v.cap = b - a;
        for (int i = a; i < b; i++)
            v.data[v.len++] = i;
    }
    return v;
}

/* ---- strings ---- */

char *str_dup(const char *s) {
    size_t n = strlen(s);
    char *d = xmalloc(n + 1);
    memcpy(d, s, n + 1);
    return d;
}

char *str_slice(const char *s, int a, int b) {
    int n = b > a ? b - a : 0;
    char *d = xmalloc((size_t)n + 1);
    memcpy(d, s + a, (size_t)n);
    d[n] = '\0';
    return d;
}

char *str_upper(const char *s) {
    char *d = str_dup(s);
    for (char *p = d; *p; p++)
        if (*p >= 'a' && *p <= 'z')
            *p = (char)(*p - 'a' + 'A');
    return d;
}

char *str_lower(const char *s) {
    char *d = str_dup(s);
    for (char *p = d; *p; p++)
        if (*p >= 'A' && *p <= 'Z')
            *p = (char)(*p - 'A' + 'a');
    return d;
}

char *str_fmt(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(NULL, 0, fmt, ap);
    va_end(ap);
    char *d = xmalloc((size_t)n + 1);
    va_start(ap, fmt);
    vsnprintf(d, (size_t)n + 1, fmt, ap);
    va_end(ap);
    return d;
}

bool str_eq(const char *a, const char *b) {
    return strcmp(a, b) == 0;
}

bool str_starts(const char *s, const char *prefix) {
    return strncmp(s, prefix, strlen(prefix)) == 0;
}

bool str_contains(const char *s, const char *part) {
    return strstr(s, part) != NULL;
}

StrVec str_split(const char *s, const char *sep) {
    StrVec out = {NULL, 0, 0};
    size_t k = strlen(sep);
    const char *start = s;
    for (;;) {
        const char *at = strstr(start, sep);
        if (!at) {
            VEC_PUSH(&out, str_dup(start));
            return out;
        }
        VEC_PUSH(&out, str_slice(start, 0, (int)(at - start)));
        start = at + k;
    }
}

void str_split_inplace(char *s, char sep, StrVec *out) {
    out->len = 0;
    char *start = s;
    for (char *p = s;; p++) {
        if (*p == sep) {
            *p = '\0';
            VEC_PUSH(out, start);
            start = p + 1;
        } else if (*p == '\0') {
            VEC_PUSH(out, start);
            return;
        }
    }
}

/* ---- string buffers ---- */

void sb_init(StrBuf *b) {
    b->cap = 16;
    b->len = 0;
    b->data = xmalloc((size_t)b->cap);
    b->data[0] = '\0';
}

void sb_clear(StrBuf *b) {
    b->len = 0;
    b->data[0] = '\0';
}

static void sb_reserve(StrBuf *b, int extra) {
    if (b->len + extra + 1 <= b->cap)
        return;
    int n = b->cap * 2;
    while (n < b->len + extra + 1)
        n *= 2;
    b->data = xrealloc(b->data, (size_t)n);
    b->cap = n;
}

void sb_addn(StrBuf *b, const char *s, int n) {
    sb_reserve(b, n);
    memcpy(b->data + b->len, s, (size_t)n);
    b->len += n;
    b->data[b->len] = '\0';
}

void sb_add(StrBuf *b, const char *s) {
    sb_addn(b, s, (int)strlen(s));
}

void sb_addc(StrBuf *b, char c) {
    sb_reserve(b, 1);
    b->data[b->len++] = c;
    b->data[b->len] = '\0';
}

void sb_add_long(StrBuf *b, int64_t v) {
    char tmp[24];
    int n = 0;
    uint64_t u = v < 0 ? 0 - (uint64_t)v : (uint64_t)v;
    do {
        tmp[n++] = (char)('0' + u % 10);
        u /= 10;
    } while (u > 0);
    if (v < 0)
        tmp[n++] = '-';
    sb_reserve(b, n);
    while (n > 0)
        b->data[b->len++] = tmp[--n];
    b->data[b->len] = '\0';
}

void sb_fill(StrBuf *b, char c, int n) {
    if (n <= 0)
        return;
    sb_reserve(b, n);
    memset(b->data + b->len, c, (size_t)n);
    b->len += n;
    b->data[b->len] = '\0';
}

char *sb_take(StrBuf *b) {
    char *s = b->data;
    sb_init(b);
    return s;
}

/* ---- hash maps ---- */

#define SLOT_EMPTY (-1)
#define SLOT_REMOVED (-2)

static uint64_t hash_long(int64_t k) {
    uint64_t x = (uint64_t)k;
    x ^= x >> 33;
    x *= 0xff51afd7ed558ccdULL;
    x ^= x >> 33;
    x *= 0xc4ceb9fe1a85ec53ULL;
    x ^= x >> 33;
    return x;
}

static uint64_t hash_str(const char *s) {
    uint64_t h = 1469598103934665603ULL;
    for (; *s; s++) {
        h ^= (unsigned char)*s;
        h *= 1099511628211ULL;
    }
    return h;
}

static int *new_slots(int n) {
    int *s = xmalloc((size_t)n * sizeof(int));
    for (int i = 0; i < n; i++)
        s[i] = SLOT_EMPTY;
    return s;
}

static int slots_for(int count) {
    int n = 8;
    while (n < (count + 1) * 2)
        n *= 2;
    return n;
}

void intmap_init(IntMap *m) {
    memset(m, 0, sizeof *m);
}

void intmap_free(IntMap *m) {
    free(m->entries);
    free(m->slots);
    intmap_init(m);
}

static int intmap_find(const IntMap *m, int64_t key) {
    if (m->nslots == 0)
        return -1;
    int mask = m->nslots - 1;
    int i = (int)(hash_long(key) & (uint64_t)mask);
    for (;;) {
        int e = m->slots[i];
        if (e == SLOT_EMPTY)
            return -1;
        if (e >= 0 && m->entries[e].key == key)
            return i;
        i = (i + 1) & mask;
    }
}

/* drops removed entries and rebuilds the slots for the live ones */
static void intmap_rehash(IntMap *m) {
    int n = 0;
    for (int e = 0; e < m->len; e++)
        if (m->entries[e].live)
            m->entries[n++] = m->entries[e];
    m->len = n;
    free(m->slots);
    m->nslots = slots_for(n);
    m->slots = new_slots(m->nslots);
    int mask = m->nslots - 1;
    for (int e = 0; e < n; e++) {
        int i = (int)(hash_long(m->entries[e].key) & (uint64_t)mask);
        while (m->slots[i] != SLOT_EMPTY)
            i = (i + 1) & mask;
        m->slots[i] = e;
    }
}

MapVal *intmap_get(const IntMap *m, int64_t key) {
    int s = intmap_find(m, key);
    return s < 0 ? NULL : &m->entries[m->slots[s]].val;
}

void intmap_put(IntMap *m, int64_t key, MapVal val) {
    int s = intmap_find(m, key);
    if (s >= 0) {
        m->entries[m->slots[s]].val = val;
        return;
    }
    if ((m->len + 1) * 4 > m->nslots * 3)
        intmap_rehash(m);
    if (m->len == m->cap)
        m->entries = vec_grow(m->entries, &m->cap, sizeof *m->entries);
    int e = m->len++;
    m->entries[e].key = key;
    m->entries[e].val = val;
    m->entries[e].live = true;
    m->count++;
    int mask = m->nslots - 1;
    int i = (int)(hash_long(key) & (uint64_t)mask);
    while (m->slots[i] >= 0)
        i = (i + 1) & mask;
    m->slots[i] = e;
}

bool intmap_remove(IntMap *m, int64_t key) {
    int s = intmap_find(m, key);
    if (s < 0)
        return false;
    m->entries[m->slots[s]].live = false;
    m->slots[s] = SLOT_REMOVED;
    m->count--;
    return true;
}

void strmap_init(StrMap *m) {
    memset(m, 0, sizeof *m);
}

void strmap_free(StrMap *m) {
    for (int e = 0; e < m->len; e++)
        free(m->entries[e].key);
    free(m->entries);
    free(m->slots);
    strmap_init(m);
}

static int strmap_find(const StrMap *m, const char *key, uint64_t h) {
    if (m->nslots == 0)
        return -1;
    int mask = m->nslots - 1;
    int i = (int)(h & (uint64_t)mask);
    for (;;) {
        int e = m->slots[i];
        if (e == SLOT_EMPTY)
            return -1;
        if (e >= 0 && m->entries[e].hash == h && strcmp(m->entries[e].key, key) == 0)
            return i;
        i = (i + 1) & mask;
    }
}

static void strmap_rehash(StrMap *m) {
    int n = 0;
    for (int e = 0; e < m->len; e++) {
        if (m->entries[e].live)
            m->entries[n++] = m->entries[e];
        else
            free(m->entries[e].key);
    }
    m->len = n;
    free(m->slots);
    m->nslots = slots_for(n);
    m->slots = new_slots(m->nslots);
    int mask = m->nslots - 1;
    for (int e = 0; e < n; e++) {
        int i = (int)(m->entries[e].hash & (uint64_t)mask);
        while (m->slots[i] != SLOT_EMPTY)
            i = (i + 1) & mask;
        m->slots[i] = e;
    }
}

MapVal *strmap_get(const StrMap *m, const char *key) {
    int s = strmap_find(m, key, hash_str(key));
    return s < 0 ? NULL : &m->entries[m->slots[s]].val;
}

void strmap_put(StrMap *m, const char *key, MapVal val) {
    uint64_t h = hash_str(key);
    int s = strmap_find(m, key, h);
    if (s >= 0) {
        m->entries[m->slots[s]].val = val;
        return;
    }
    if ((m->len + 1) * 4 > m->nslots * 3)
        strmap_rehash(m);
    if (m->len == m->cap)
        m->entries = vec_grow(m->entries, &m->cap, sizeof *m->entries);
    int e = m->len++;
    m->entries[e].key = str_dup(key);
    m->entries[e].hash = h;
    m->entries[e].val = val;
    m->entries[e].live = true;
    m->count++;
    int mask = m->nslots - 1;
    int i = (int)(h & (uint64_t)mask);
    while (m->slots[i] >= 0)
        i = (i + 1) & mask;
    m->slots[i] = e;
}

bool strmap_remove(StrMap *m, const char *key) {
    int s = strmap_find(m, key, hash_str(key));
    if (s < 0)
        return false;
    m->entries[m->slots[s]].live = false;
    m->slots[s] = SLOT_REMOVED;
    m->count--;
    return true;
}

/* ---- stable merge sort ---- */

static void merge_pass(char *a, char *tmp, size_t lo, size_t hi, size_t size, BeforeFn before,
                       void *ctx) {
    if (hi - lo < 2)
        return;
    size_t mid = lo + (hi - lo) / 2;
    merge_pass(a, tmp, lo, mid, size, before, ctx);
    merge_pass(a, tmp, mid, hi, size, before, ctx);
    /* already in order: nothing to merge */
    if (!before(a + mid * size, a + (mid - 1) * size, ctx))
        return;
    size_t i = lo, j = mid, k = lo;
    while (i < mid && j < hi) {
        /* take from the right only when it must come first: equal items keep their order */
        if (before(a + j * size, a + i * size, ctx)) {
            memcpy(tmp + k * size, a + j * size, size);
            j++;
        } else {
            memcpy(tmp + k * size, a + i * size, size);
            i++;
        }
        k++;
    }
    if (i < mid)
        memcpy(tmp + k * size, a + i * size, (mid - i) * size);
    else if (j < hi)
        memcpy(tmp + k * size, a + j * size, (hi - j) * size);
    memcpy(a + lo * size, tmp + lo * size, (hi - lo) * size);
}

void merge_sort(void *base, size_t n, size_t size, BeforeFn before, void *ctx) {
    if (n < 2)
        return;
    char *tmp = xmalloc(n * size);
    merge_pass(base, tmp, 0, n, size, before, ctx);
    free(tmp);
}
