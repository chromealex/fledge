#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(void) {
    volatile int64_t vn = 50000000; int64_t n = vn;
    uint8_t *composite = calloc(n + 1, 1);
    int64_t count = 0;
    for (int64_t i = 2; i <= n; i++)
        if (!composite[i]) {
            count++;
            for (int64_t j = i * i; j <= n; j += i) composite[j] = 1;
        }
    printf("%lld\n", (long long)count);
}
