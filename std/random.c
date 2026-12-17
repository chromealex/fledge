// Native part of the module random: xoshiro256** seeded through splitmix64, one sequence per program.
// The same seed gives the same numbers on every machine.
#include <stdint.h>
#include <string.h>
#include <stdlib.h>
#include <time.h>
#if defined(__linux__)
#include <sys/random.h>
#endif

static uint64_t rn_s[4];
static int rn_ready;

static uint64_t rn_mix(uint64_t *x) {
    uint64_t z = (*x += 0x9e3779b97f4a7c15ull);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}

void rn_seed(int64_t n) {
    uint64_t x = (uint64_t)n;
    for (int i = 0; i < 4; i++) rn_s[i] = rn_mix(&x);
    rn_ready = 1;
}

static void rn_start(void) {
    int64_t n = 0;
#if defined(__APPLE__)
    arc4random_buf(&n, sizeof n);
#elif defined(__linux__)
    if (getrandom(&n, sizeof n, 0) != sizeof n) n = (int64_t)(uintptr_t)&n ^ (int64_t)time(0);
#else
    n = (int64_t)(uintptr_t)&n;
#endif
    rn_seed(n);
}

static inline uint64_t rn_rotl(uint64_t x, int k) { return (x << k) | (x >> (64 - k)); }

uint64_t rn_bits(void) {
    if (__builtin_expect(!rn_ready, 0)) rn_start();
    uint64_t *s = rn_s, r = rn_rotl(s[1] * 5, 7) * 9, t = s[1] << 17;
    s[2] ^= s[0]; s[3] ^= s[1]; s[1] ^= s[2]; s[0] ^= s[3];
    s[2] ^= t; s[3] = rn_rotl(s[3], 45);
    return r;
}

/* Number from a to b, both included (a <= b), without bias (Lemire's method). */
int64_t rn_int(int64_t a, int64_t b) {
    uint64_t r = (uint64_t)b - (uint64_t)a + 1;
    if (r == 0) return (int64_t)rn_bits();
    unsigned __int128 m = (unsigned __int128)rn_bits() * r;
    if ((uint64_t)m < r) {
        uint64_t t = -r % r;
        while ((uint64_t)m < t) m = (unsigned __int128)rn_bits() * r;
    }
    return (int64_t)((uint64_t)a + (uint64_t)(m >> 64));
}

double rn_float(void) { return (double)(rn_bits() >> 11) * 0x1.0p-53; }

/* Fisher-Yates over n items of size bytes each at p: for i from n - 1 down to 1, swap i with rn_int(0, i). */
void rn_shuffle(void *p, int64_t n, int64_t size) {
    char *a = p, t[64];
    for (int64_t i = n - 1; i > 0; i--) {
        int64_t j = rn_int(0, i);
        if (j == i) continue;
        for (int64_t k = 0; k < size; k += (int64_t)sizeof t) {
            size_t m = (size_t)(size - k < (int64_t)sizeof t ? size - k : (int64_t)sizeof t);
            memcpy(t, a + i * size + k, m); memcpy(a + i * size + k, a + j * size + k, m); memcpy(a + j * size + k, t, m);
        }
    }
}
