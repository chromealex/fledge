// Native part of the module random: xoshiro256** seeded through splitmix64, one sequence per program.
// The same seed gives the same numbers on every machine.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE // tm_gmtoff, getrandom on Linux
#endif
#include <stdint.h>
#include <string.h>
#include <stdlib.h>
#include <time.h>
#if defined(__linux__)
#include <sys/random.h>
#endif
// fdg: inline
// Copied into each unit of a release build that may call it (src/inline.rs); its state is in one place.
#if defined(FDG_HOME)
#define FDG_SHARED
#elif defined(TN_UNIT)
#define FDG_SHARED extern
#else
#define FDG_SHARED static
#endif

// One sequence for the whole program. In the library, fledge run and fledge build read it directly (clif.rs).
#if defined(TN_UNIT) || defined(TN_ONE)
#define RN_STATE FDG_SHARED
#else
#define RN_STATE
#endif
RN_STATE uint64_t fdg_random_s[4];
RN_STATE int32_t fdg_random_on;
#define rn_s fdg_random_s
#define rn_ready fdg_random_on

static uint64_t rn_mix(uint64_t *x) {
    uint64_t z = (*x += 0x9e3779b97f4a7c15ull);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}

void fdg_random_seed(int64_t n) {
    uint64_t x = (uint64_t)n;
    for (int i = 0; i < 4; i++) rn_s[i] = rn_mix(&x);
    rn_ready = 1;
}

static void rn_start(void) {
    int64_t n = 0;
#if defined(__APPLE__) || defined(__ANDROID__) // Android has getrandom only from API 28 on
    arc4random_buf(&n, sizeof n);
#elif defined(__linux__)
    if (getrandom(&n, sizeof n, 0) != sizeof n) n = (int64_t)(uintptr_t)&n ^ (int64_t)time(0);
#else
    n = (int64_t)(uintptr_t)&n;
#endif
    fdg_random_seed(n);
}

static inline uint64_t rn_rotl(uint64_t x, int k) { return (x << k) | (x >> (64 - k)); }

// Inlined into each caller: a call costs about as much as the generator (fledge run calls the library).
#define RN_HOT static inline __attribute__((always_inline))

/* The state s after one step of the generator (xoshiro256). */
RN_HOT void rn_move(uint64_t *s) {
    uint64_t t = s[1] << 17;
    s[2] ^= s[0]; s[3] ^= s[1]; s[1] ^= s[2]; s[0] ^= s[3];
    s[2] ^= t; s[3] = rn_rotl(s[3], 45);
}

/* 64 random bits, all of them good: xoshiro256**. */
RN_HOT uint64_t rn_step(uint64_t *s) {
    uint64_t r = rn_rotl(s[1] * 5, 7) * 9;
    rn_move(s);
    return r;
}

/* The upper 53 of 64 random bits, for a double: xoshiro256+, which its authors (Blackman and Vigna) recommend
   for that. Its lowest bits are weak, so nothing else may use them. */
RN_HOT uint64_t rn_step53(uint64_t *s) {
    uint64_t r = s[0] + s[3];
    rn_move(s);
    return r >> 11;
}

RN_HOT uint64_t *rn_state(void) {
    if (__builtin_expect(!rn_ready, 0)) rn_start();
    return rn_s;
}

uint64_t fdg_random_bits(void) { return rn_step(rn_state()); }

/* Number from a to b, both included (a <= b), without bias (Lemire's method), from state s. */
RN_HOT int64_t rn_int(uint64_t *s, int64_t a, int64_t b) {
    uint64_t r = (uint64_t)b - (uint64_t)a + 1;
    if (r == 0) return (int64_t)rn_step(s);
    unsigned __int128 m = (unsigned __int128)rn_step(s) * r;
    if ((uint64_t)m < r) {
        uint64_t t = -r % r;
        while ((uint64_t)m < t) m = (unsigned __int128)rn_step(s) * r;
    }
    return (int64_t)((uint64_t)a + (uint64_t)(m >> 64));
}

/* For fledge run and build: their code reads the state, so it is seeded when the program starts. */
void fdg_random_start(void) { rn_state(); }

/* For fledge run and build, whose code did the first draw of rn_int: m and h are its low and high bits. */
uint64_t fdg_random_again(uint64_t m, uint64_t h, uint64_t r) {
    uint64_t t = -r % r, *s = rn_state();
    while (m < t) { unsigned __int128 x = (unsigned __int128)rn_step(s) * r; m = (uint64_t)x; h = (uint64_t)(x >> 64); }
    return h;
}

double fdg_random_float(void) { return (double)rn_step53(rn_state()) * 0x1.0p-53; }

int32_t fdg_random_int(int32_t a, int32_t b) { return (int32_t)rn_int(rn_state(), a, b); }

/* A Fledge array, as runtime.c has it. */
typedef struct { int32_t len, cap; void *p; } rn_arr;

/* Position of a random item of a, or -1 if it is empty, for random.pick. */
int32_t fdg_random_index(const rn_arr *a) { return a->len ? (int32_t)rn_int(rn_state(), 0, a->len - 1) : -1; }

/* Fisher-Yates over the items of a, each size bytes: for i from len - 1 down to 1, swap i with rn_int(0, i).
   The state is a local copy meanwhile, so that the compiler keeps it in registers: the items could be anywhere. */
#define RN_SHUFFLE(T) { \
    T *p = a->p; \
    for (int64_t i = (int64_t)a->len - 1; i > 0; i--) { int64_t j = rn_int(s, 0, i); T t = p[i]; p[i] = p[j]; p[j] = t; } \
    break; }
void fdg_random_shuffle(rn_arr *a, int64_t size) {
    typedef struct { uint64_t a, b; } rn_16;
    uint64_t s[4];
    memcpy(s, rn_state(), sizeof s);
    switch (size) {
    case 1: RN_SHUFFLE(uint8_t)
    case 2: RN_SHUFFLE(uint16_t)
    case 4: RN_SHUFFLE(uint32_t)
    case 8: RN_SHUFFLE(uint64_t)
    default: RN_SHUFFLE(rn_16)
    }
    memcpy(rn_s, s, sizeof s);
}
