// Q32.32 feedback. Both the product and the sum saturate separately.
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

static int64_t saturate(__int128 x) {
    if (x > INT64_MAX) return INT64_MAX;
    if (x < INT64_MIN) return INT64_MIN;
    return (int64_t)x;
}

int main(int argc, char **argv) {
    if (argc != 4) return 2;
    int steps = atoi(argv[1]);
    int64_t gain = strtoll(argv[2], NULL, 10);
    int64_t x = strtoll(argv[3], NULL, 10);
    int64_t checksum = 0;
    for (int i = 0; i < steps; i++) {
        int64_t drive = ((int64_t)i * 3571 & 4294967295) - 2147483648;
        int64_t product = saturate((__int128)x * gain / 4294967296);
        x = saturate((__int128)product + drive);
        checksum ^= x;
    }
    printf("%" PRId64 "\n%" PRId64 "\n", x, checksum);
    return 0;
}
