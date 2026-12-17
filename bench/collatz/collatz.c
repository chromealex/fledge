#include <stdint.h>
#include <stdio.h>
int main(void) {
    volatile int32_t vlimit = 5000000; int32_t limit = vlimit, best = 0, best_n = 0;
    for (int32_t i = 1; i < limit; i++) {
        int64_t n = i; int32_t steps = 0;
        while (n != 1) { n = (n & 1) == 0 ? n >> 1 : 3 * n + 1; steps++; }
        if (steps > best) { best = steps; best_n = i; }
    }
    printf("%lld\n", (long long)best_n);
}
