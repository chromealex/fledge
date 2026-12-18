// 50 million floats from 0 to 1; prints a hundred times their mean.
// The generator is xoshiro256**, as in Fledge.
#include <stdint.h>
#include <stdio.h>

static uint64_t s[4];

static uint64_t rotl(uint64_t x, int k) { return (x << k) | (x >> (64 - k)); }

static uint64_t next(void) {
    uint64_t r = rotl(s[1] * 5, 7) * 9, t = s[1] << 17;
    s[2] ^= s[0]; s[3] ^= s[1]; s[1] ^= s[2]; s[0] ^= s[3];
    s[2] ^= t; s[3] = rotl(s[3], 45);
    return r;
}

static void seed(uint64_t x) {
    for (int i = 0; i < 4; i++) {
        uint64_t z = (x += 0x9e3779b97f4a7c15ull);
        z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
        z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
        s[i] = z ^ (z >> 31);
    }
}

int main(void) {
    seed(7);
    int n = 50000000;
    double sum = 0.0;
    for (int i = 0; i < n; i++) sum += (double)(next() >> 11) * 0x1.0p-53;
    printf("%lld\n", (long long)(sum / n * 100.0 + 0.5));
    return 0;
}
