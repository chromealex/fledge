// generic.fdg in C, which has no generics: one function per type, as in hand.fdg
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int64_t *items; size_t len, cap; } LongStack;
typedef struct { double *items; size_t len, cap; } FloatStack;

static int32_t search_long(const int64_t *a, size_t n, int64_t x) {
    size_t lo = 0, hi = n;
    while (lo < hi) {
        size_t mid = (lo + hi) / 2;
        if (a[mid] < x) lo = mid + 1;
        else hi = mid;
    }
    return (int32_t)lo;
}
static int32_t search_float(const double *a, size_t n, double x) {
    size_t lo = 0, hi = n;
    while (lo < hi) {
        size_t mid = (lo + hi) / 2;
        if (a[mid] < x) lo = mid + 1;
        else hi = mid;
    }
    return (int32_t)lo;
}
static int64_t dot_long(const int64_t *a, const int64_t *b, size_t n, int64_t zero) {
    int64_t s = zero;
    for (size_t i = 0; i < n; i++) s += a[i] * b[i];
    return s;
}
static double dot_float(const double *a, const double *b, size_t n, double zero) {
    double s = zero;
    for (size_t i = 0; i < n; i++) s += a[i] * b[i];
    return s;
}
static void put_long(LongStack *s, int64_t x) {
    if (s->len == s->cap) s->cap = s->cap ? s->cap * 2 : 8, s->items = realloc(s->items, s->cap * sizeof *s->items);
    s->items[s->len++] = x;
}
static void put_float(FloatStack *s, double x) {
    if (s->len == s->cap) s->cap = s->cap ? s->cap * 2 : 8, s->items = realloc(s->items, s->cap * sizeof *s->items);
    s->items[s->len++] = x;
}
static int take_long(LongStack *s, int64_t *x) {
    if (!s->len) return 0;
    *x = s->items[--s->len];
    return 1;
}
static int take_float(FloatStack *s, double *x) {
    if (!s->len) return 0;
    *x = s->items[--s->len];
    return 1;
}

int main(int argc, char **argv) {
    const int n = 1000000;
    if (!strcmp(argv[1], "search")) {
        int64_t *ints = malloc(n * sizeof *ints);
        double *floats = malloc(n * sizeof *floats);
        for (int i = 0; i < n; i++) ints[i] = (int64_t)i * 3, floats[i] = i * 0.5;
        uint64_t r = 12345;
        int64_t found = 0;
        for (int k = 0; k < 1000000; k++) {
            r = r * 6364136223846793005ULL + 1442695040888963407ULL;
            int64_t x = (int64_t)(r >> 33) % ((int64_t)n * 3);
            found += search_long(ints, n, x);
            found += search_float(floats, n, (double)x * 0.25);
        }
        printf("%lld\n", (long long)found);
    } else if (!strcmp(argv[1], "dot")) {
        double *fs = malloc(n * sizeof *fs);
        int64_t *ls = malloc(n * sizeof *ls);
        for (int i = 0; i < n; i++) fs[i] = (i % 1000) * 0.5, ls[i] = i % 1000;
        double d = 0;
        int64_t e = 0;
        for (int k = 0; k < 400; k++) d += dot_float(fs, fs, n, 0.0), e += dot_long(ls, ls, n, 0);
        printf("%lld\n%lld\n", (long long)d, (long long)e);
    } else {
        LongStack s = {0};
        FloatStack t = {0};
        int64_t total = 0, x;
        double ftotal = 0, y;
        for (int64_t i = 0; i < 40000000; i++) {
            put_long(&s, i);
            put_float(&t, (double)(i % 100));
            if (i % 3 == 0) {
                if (take_long(&s, &x)) total += x;
                if (take_float(&t, &y)) ftotal += y;
            }
        }
        while (s.len) {
            if (take_long(&s, &x)) total += x;
            if (take_float(&t, &y)) ftotal += y;
        }
        printf("%lld\n%lld\n", (long long)total, (long long)ftotal);
    }
}
