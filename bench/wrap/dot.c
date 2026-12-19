#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#ifdef STOPS
static int32_t dot(const int32_t *a, const int32_t *b, int32_t n) {
    int32_t s = 0, p;
    for (int32_t i = 0; i < n; i++)
        if (__builtin_mul_overflow(a[i], b[i], &p) || __builtin_add_overflow(s, p, &s)) abort();
    return s;
}
#else
static int32_t dot(const int32_t *a, const int32_t *b, int32_t n) {
    int32_t s = 0;
    for (int32_t i = 0; i < n; i++) s += a[i] * b[i];
    return s;
}
#endif
int main(void) {
    volatile int32_t vn = 4096; int32_t n = vn;
    int32_t *a = malloc(n * sizeof *a), *b = malloc(n * sizeof *b);
    for (int32_t i = 0; i < n; i++) { a[i] = i % 13; b[i] = i % 7; }
    int64_t total = 0;
    for (int32_t r = 0; r < 1000000; r++) { a[r & (n - 1)] = r & 15; total += dot(a, b, n); }
    printf("%lld\n", (long long)total);
}
