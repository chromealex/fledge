// pmap: fill out[i] = floor(sqrt(i)) for i < n with an OpenMP parallel loop, then sum it with a reduction.
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    int64_t n = argc > 1 ? atoll(argv[1]) : 100000000;
    uint32_t *out = malloc(n * sizeof *out);
#pragma omp parallel for schedule(static)
    for (int64_t i = 0; i < n; i++)
        out[i] = (uint32_t)sqrt((double)i);
    int64_t total = 0;
#pragma omp parallel for reduction(+ : total) schedule(static)
    for (int64_t i = 0; i < n; i++)
        total += out[i];
    printf("%lld\n", (long long)total);
    free(out);
    return 0;
}
