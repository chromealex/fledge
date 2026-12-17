#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(void) {
    volatile int64_t vn = 800; int64_t n = vn;
    double *a = malloc(n * n * 8), *b = malloc(n * n * 8), *c = calloc(n * n, 8);
    for (int64_t i = 0; i < n * n; i++) { a[i] = (double)(i % 7); b[i] = (double)(i % 5); }
    for (int64_t i = 0; i < n; i++)
        for (int64_t k = 0; k < n; k++) {
            double x = a[i * n + k];
            for (int64_t j = 0; j < n; j++) c[i * n + j] += x * b[k * n + j];
        }
    double sum = 0;
    for (int64_t i = 0; i < n * n; i++) sum += c[i];
    printf("%lld\n", (long long)sum);
}
