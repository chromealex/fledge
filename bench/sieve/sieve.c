#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(void) {
    volatile int32_t vn = 50000000; int32_t n = vn;
    uint8_t *composite = calloc(n + 1, 1);
    int32_t count = 0;
    for (int32_t i = 2; i <= n; i++)
        if (!composite[i]) {
            count++;
            for (int64_t j = (int64_t)i * i; j <= n; j += i) composite[j] = 1;
        }
    printf("%lld\n", (long long)count);
}
