#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    volatile int64_t vn = 5000000;
    int64_t n = vn, total = 0;
    int32_t *xs = malloc((size_t)n * sizeof *xs);
    for (int64_t i = 0; i < n; i++) xs[i] = (int32_t)(i * 7919 % 1000003);
    for (int32_t r = 1; r < 21; r++) {
        int32_t low = r * 40000;
        for (int64_t i = 0; i < n; i++)
            if (xs[i] > low) total += xs[i] * r % 1000;
    }
    printf("%lld\n", (long long)total);
    free(xs);
}
