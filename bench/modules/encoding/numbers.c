// Writes 4 million u32 (little endian) and f64 (big endian) numbers as bytes, then reads them back.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    uint32_t n = 4000000;
    uint8_t *data = malloc((size_t)n * 12), *p = data;
    for (uint32_t i = 0; i < n; i++) {
        uint32_t v = i * 2654435761u;
        for (int b = 0; b < 4; b++) *p++ = (uint8_t)(v >> 8 * b);
        double x = i * 0.5;
        uint64_t u;
        memcpy(&u, &x, 8);
        for (int b = 7; b >= 0; b--) *p++ = (uint8_t)(u >> 8 * b);
    }
    long long ints = 0;
    double floats = 0.0;
    for (uint32_t k = 0; k < n; k++) {
        const uint8_t *q = data + (size_t)k * 12;
        ints += (uint32_t)q[0] | (uint32_t)q[1] << 8 | (uint32_t)q[2] << 16 | (uint32_t)q[3] << 24;
        uint64_t u = 0;
        for (int b = 0; b < 8; b++) u = u << 8 | q[4 + b];
        double x;
        memcpy(&x, &u, 8);
        floats += x;
    }
    printf("%zu\n%lld\n%lld\n", (size_t)(p - data), ints, (long long)floats);
    return 0;
}
