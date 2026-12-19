// psum: sum of the Collatz steps of 1..n with an OpenMP parallel loop and a reduction.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int64_t steps(int64_t x) {
    int64_t s = 0;
    while (x != 1) {
        x = x % 2 == 0 ? x / 2 : 3 * x + 1;
        s++;
    }
    return s;
}

int main(int argc, char **argv) {
    int64_t n = argc > 1 ? atoll(argv[1]) : 20000000;
    int64_t total = 0;
#pragma omp parallel for reduction(+ : total) schedule(dynamic, 4096)
    for (int64_t i = 1; i <= n; i++)
        total += steps(i);
    printf("%lld\n", (long long)total);
    return 0;
}
