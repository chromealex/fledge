// Native part of the module prop: the choices that generators draw in a property test.
//
// Every value that prop makes comes from a row of choices, each a number from 0 to a bound. `fledge test`
// (src/prop.rs) runs a test many times: first with random choices from a seed, and when a run fails, again with
// smaller rows of choices that it changes by hand (shrinking). Generators make simpler values from smaller
// choices, so a row that is short and small gives a small counterexample, also through generators of the program.
// Outside `fledge test` the choices come from the seed 0, so a program gives the same values in every mode.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define PR_MAX (1 << 16) // choices per run; more are 0 and not kept
#define PR_NOTES 20      // values shown per failing case
#define PR_NOTE 600      // bytes per value shown

static uint64_t pr_s[4];
static int pr_ready;
static const uint64_t *pr_in; // choices to replay, or 0 for random ones
static int64_t pr_nin, pr_pos;
static uint64_t *pr_out; // choices made in this run
static int64_t pr_nout, pr_cap;
static char *pr_notes; // the values shown, as JSON strings with commas between
static size_t pr_nlen, pr_ncap;
static int pr_count; // values shown
static int64_t pr_want, pr_size = 100;
static int pr_rejected;

static uint64_t pr_mix(uint64_t *x) {
    uint64_t z = (*x += 0x9e3779b97f4a7c15ull);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}
static void pr_seed(uint64_t n) {
    for (int i = 0; i < 4; i++) pr_s[i] = pr_mix(&n);
    pr_ready = 1;
}
static inline uint64_t pr_rotl(uint64_t x, int k) { return (x << k) | (x >> (64 - k)); }
static uint64_t pr_next(void) {
    if (!pr_ready) pr_seed(0);
    uint64_t r = pr_rotl(pr_s[1] * 5, 7) * 9, t = pr_s[1] << 17;
    pr_s[2] ^= pr_s[0]; pr_s[3] ^= pr_s[1]; pr_s[1] ^= pr_s[2]; pr_s[0] ^= pr_s[3];
    pr_s[2] ^= t; pr_s[3] = pr_rotl(pr_s[3], 45);
    return r;
}
// a number from 0 to n, every one equally likely
static uint64_t pr_below(uint64_t n) {
    if (n == UINT64_MAX) return pr_next();
    uint64_t m = n + 1, lim = UINT64_MAX - UINT64_MAX % m, x;
    do x = pr_next(); while (x >= lim);
    return x % m;
}

// A choice from 0 to n.
int64_t fdg_prop_draw(int64_t n) {
    if (n <= 0) return 0;
    if (pr_pos >= PR_MAX) return 0;
    uint64_t v;
    if (pr_in) {
        v = pr_pos < pr_nin ? pr_in[pr_pos] : 0;
        if (v > (uint64_t)n) v = (uint64_t)n;
    } else v = pr_below((uint64_t)n);
    pr_pos++;
    if (pr_nout == pr_cap) {
        int64_t c = pr_cap ? pr_cap * 2 : 256;
        uint64_t *o = realloc(pr_out, (size_t)c * sizeof *o);
        if (!o) return (int64_t)v;
        pr_out = o; pr_cap = c;
    }
    pr_out[pr_nout++] = v;
    return (int64_t)v;
}
// How large values should be: from 0 in the first case of a test to 100.
int64_t fdg_prop_size(void) { return pr_size; }
// How many cases the current test wants, from prop.cases(n).
void fdg_prop_cases(int64_t n) { pr_want = n < 1 ? 1 : n; }
// prop.assume(false): the case does not count.
void fdg_prop_reject(void) { pr_rejected = 1; }

static void pr_put(const char *s, size_t n) {
    if (pr_nlen + n + 1 > pr_ncap) {
        size_t c = (pr_nlen + n + 1) * 2;
        char *x = realloc(pr_notes, c);
        if (!x) return;
        pr_notes = x; pr_ncap = c;
    }
    memcpy(pr_notes + pr_nlen, s, n);
    pr_nlen += n;
    pr_notes[pr_nlen] = 0;
}
// A value that a generator made, as text: shown when the case fails.
void fdg_prop_note(const char *s, int64_t n) {
    if (pr_count >= PR_NOTES) return;
    pr_count++;
    if (pr_nlen) pr_put(",", 1);
    pr_put("\"", 1);
    int64_t k = n > PR_NOTE ? PR_NOTE : n;
    for (int64_t i = 0; i < k; i++) {
        unsigned char c = (unsigned char)s[i];
        char e[8];
        if (c == '"' || c == '\\') { e[0] = '\\'; e[1] = (char)c; pr_put(e, 2); }
        else if (c == '\n') pr_put("\\n", 2);
        else if (c < 32 || c == 127) {
            static const char hex[] = "0123456789abcdef";
            memcpy(e, "\\u00", 4); e[4] = hex[c >> 4]; e[5] = hex[c & 15]; pr_put(e, 6);
        } else pr_put((const char *)&s[i], 1);
    }
    if (k < n) {
        // not in the middle of a UTF-8 character
        while (pr_nlen && ((unsigned char)pr_notes[pr_nlen - 1] & 0xc0) == 0x80) pr_nlen--;
        if (pr_nlen && (unsigned char)pr_notes[pr_nlen - 1] >= 0xc0) pr_nlen--;
        pr_put("...", 3);
    }
    pr_put("\"", 1);
}

// a choice from 0 to n for any u64 n
static uint64_t pr_draw_u(uint64_t n) {
    if (n <= (uint64_t)INT64_MAX) return (uint64_t)fdg_prop_draw((int64_t)n);
    uint64_t v = ((uint64_t)fdg_prop_draw((int64_t)(n >> 1)) << 1) | (uint64_t)fdg_prop_draw(1);
    return v > n ? n : v;
}
// A whole number: half of them up to 10, 20% up to 1000, 10% up to `big`, 20% one of `edges`; 0 is simplest.
static int64_t pr_whole(int64_t big, const int64_t *edges, int ne, int sign) {
    // the same number of choices in each class, so that shrinking can go from one class to the next
    int64_t k = fdg_prop_draw(9);
    int64_t m = fdg_prop_draw(k >= 8 ? ne - 1 : k < 5 ? 10 : k < 7 ? 1000 : big);
    int64_t s = sign ? fdg_prop_draw(1) : 0;
    if (k >= 8) return edges[m];
    return s ? -m : m;
}
// Numbers for prop.any; their ends, 0 and 1 come often.
int32_t fdg_prop_any_int(void) {
    static const int64_t e[] = {0, 1, -1, INT32_MAX, INT32_MIN, 255, 256, 65535, 65536};
    return (int32_t)pr_whole(INT32_MAX, e, 9, 1);
}
int64_t fdg_prop_any_long(void) {
    static const int64_t e[] = {0, 1, -1, INT64_MAX, INT64_MIN, (int64_t)INT32_MAX + 1, (int64_t)INT32_MIN - 1, (int64_t)UINT32_MAX + 1};
    return pr_whole(INT64_MAX, e, 8, 1);
}
uint64_t fdg_prop_any_u64(void) {
    static const uint64_t e[] = {0, 1, UINT64_MAX, (uint64_t)1 << 63, (uint64_t)UINT32_MAX + 1};
    int64_t k = fdg_prop_draw(9);
    uint64_t m = (uint64_t)fdg_prop_draw(k >= 8 ? 4 : k < 5 ? 10 : k < 7 ? 1000 : INT64_MAX);
    uint64_t low = (uint64_t)fdg_prop_draw(1); // the lowest bit of large ones
    if (k >= 8) return e[m];
    return k == 7 ? m << 1 | low : m;
}
// f64: whole numbers, decimal fractions, any size, or edges; never NaN or infinity. `wide`: f64, else f32.
static double pr_real(int wide) {
    static const double e64[] = {0.0, -0.0, 0.1, 1e-9, 1.7976931348623157e308, -1.7976931348623157e308, 2.2250738585072014e-308, 5e-324};
    static const double e32[] = {0.0, -0.0, 0.1, 1e-9, 3.4028234663852886e38, -3.4028234663852886e38, 1.1754943508222875e-38, 1.401298464324817e-45};
    int64_t k = fdg_prop_draw(9);
    if (k >= 8) {
        double x = (wide ? e64 : e32)[fdg_prop_draw(7)];
        fdg_prop_draw(1); // as the sign of the others
        return x;
    }
    double x;
    if (k < 4) x = (double)fdg_prop_draw(100);
    else if (k < 7) x = (double)fdg_prop_draw(1000000) / (double)(fdg_prop_draw(999) + 1);
    else {
        int64_t m = fdg_prop_draw(wide ? ((int64_t)1 << 53) - 1 : ((int64_t)1 << 24) - 1);
        int e = wide ? (int)fdg_prop_draw(2044) - 1074 : (int)fdg_prop_draw(250) - 149 - 23;
        x = (double)m;
        for (; e > 0; e--) x *= 2.0;
        for (; e < 0; e++) x *= 0.5;
    }
    return fdg_prop_draw(1) ? -x : x;
}
double fdg_prop_any_f64(void) { return pr_real(1); }
double fdg_prop_any_f32(void) { return pr_real(0); }
// From a to b: a is simplest, both ends come more often.
// The number from a to b for choice c: a when 0 is not in the range, else 0, 1, -1, 2, -2, ... as far as both
// sides go, then the rest of the longer side. So smaller choices give numbers nearer to 0.
static int64_t pr_near(int64_t a, int64_t b, uint64_t c) {
    if (a >= 0) return (int64_t)((uint64_t)a + c);
    if (b <= 0) return (int64_t)((uint64_t)b - c);
    uint64_t pos = (uint64_t)b, neg = (uint64_t)0 - (uint64_t)a, m = pos < neg ? pos : neg;
    if (c / 2 < m || (c / 2 == m && c % 2 == 0)) return c % 2 ? (int64_t)((c + 1) / 2) : -(int64_t)(c / 2);
    uint64_t v = c - m; // 2m + 1 gives m + 1
    return pos > neg ? (int64_t)v : (int64_t)((uint64_t)0 - v);
}
// From a to b: nearest to 0 is simplest; both ends come more often.
int32_t fdg_prop_int(int32_t a, int32_t b) {
    int64_t k = fdg_prop_draw(15);
    uint64_t c = (uint64_t)fdg_prop_draw((int64_t)b - a);
    if (k == 15) return c % 2 ? a : b;
    return (int32_t)pr_near(a, b, c);
}
int64_t fdg_prop_long(int64_t a, int64_t b) {
    int64_t k = fdg_prop_draw(15);
    uint64_t c = pr_draw_u((uint64_t)b - (uint64_t)a);
    if (k == 15) return c % 2 ? a : b;
    return pr_near(a, b, c);
}
// Like fdg_prop_int without the ends: for i8, u8, i16 and u16 of prop.any.
int32_t fdg_prop_small(int32_t a, int32_t b) { return (int32_t)pr_near(a, b, (uint64_t)fdg_prop_draw((int64_t)b - a)); }
double fdg_prop_f64(double a, double b) {
    int64_t k = fdg_prop_draw(15);
    if (k == 15) return b;
    double t = (double)fdg_prop_draw(((int64_t)1 << 53) - 1) * 0x1.0p-53, x = a + (b - a) * t;
    if (!(x == x) || x - x != 0) x = a * (1 - t) + b * t; // b - a too large
    return x < a ? a : x > b ? b : x;
}
// A number from 0 to n - 1, every one equally likely; 0 is simplest.
int32_t fdg_prop_index(int32_t n) { return (int32_t)fdg_prop_draw(n - 1); }
// Whether an array, map or str that has n items gets one more: about 1 + size/12 items on average.
int32_t fdg_prop_more(int32_t n) {
    int64_t avg = 1 + pr_size / 12, max = 8 + pr_size / 2;
    return n < max && fdg_prop_draw(avg) != 0;
}

// ---- for the test runner, src/prop.rs ----

// Starts a run: random choices from `seed`, or the n choices at `replay`.
void fledge_prop_start(uint64_t seed, int64_t size, const uint64_t *replay, int64_t n) {
    pr_seed(seed);
    pr_in = replay; pr_nin = n; pr_pos = 0;
    pr_nout = 0; pr_nlen = 0; pr_count = 0;
    if (pr_notes) pr_notes[0] = 0;
    pr_want = 0; pr_size = size; pr_rejected = 0;
}
// Ends a run; back to random choices from the seed 0, as outside of tests.
void fledge_prop_stop(void) { pr_in = 0; pr_nin = 0; pr_seed(0); }
// The choices of the last run.
int64_t fledge_prop_used(const uint64_t **out) { *out = pr_out; return pr_nout; }
// The values shown in the last run, as JSON strings with commas between.
const char *fledge_prop_notes(void) { return pr_nlen ? pr_notes : ""; }
// prop.cases(n) of the last run, or 0.
int64_t fledge_prop_wanted(void) { return pr_want; }
int fledge_prop_rejected(void) { return pr_rejected; }
