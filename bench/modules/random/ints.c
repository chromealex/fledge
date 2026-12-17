// 50 million dice of 1 to 100 from a seeded generator; prints ten times their mean.
// The generator is xoshiro256** with Lemire's unbiased range, as in Fledge.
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

static int64_t range(int64_t a, int64_t b) {
    uint64_t r = (uint64_t)(b - a + 1);
    unsigned __int128 m = (unsigned __int128)next() * r;
    if ((uint64_t)m < r) {
        uint64_t t = -r % r;
        while ((uint64_t)m < t) m = (unsigned __int128)next() * r;
    }
    return a + (int64_t)(m >> 64);
}

int main(void) {
    seed(42);
    int64_t n = 50000000, sum = 0;
    for (int64_t i = 0; i < n; i++) sum += range(1, 100);
    printf("%lld\n", (long long)((sum * 10 + n / 2) / n));
    return 0;
}
