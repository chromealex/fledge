// matmul of bench/matmul in float. Argument: n (default 800).
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    int32_t n = argc > 1 ? atoi(argv[1]) : 800;
    float *a = malloc(n * n * sizeof(float)), *b = malloc(n * n * sizeof(float)), *c = calloc(n * n, sizeof(float));
    for (int32_t i = 0; i < n * n; i++) { a[i] = (float)(i % 7); b[i] = (float)(i % 5); }
    for (int32_t i = 0; i < n; i++)
        for (int32_t k = 0; k < n; k++) {
            float x = a[i * n + k];
            for (int32_t j = 0; j < n; j++) c[i * n + j] += x * b[k * n + j];
        }
    double sum = 0;
    for (int32_t i = 0; i < n * n; i++) sum += c[i];
    printf("%lld\n", (long long)sum);
}
