#include <stdint.h>
#include <stdio.h>
int main(void) {
    volatile int64_t vlimit = 5000000; int64_t limit = vlimit, best = 0, best_n = 0;
    for (int64_t i = 1; i < limit; i++) {
        int64_t n = i, steps = 0;
        while (n != 1) { n = (n & 1) == 0 ? n >> 1 : 3 * n + 1; steps++; }
        if (steps > best) { best = steps; best_n = i; }
    }
    printf("%lld\n", (long long)best_n);
}
