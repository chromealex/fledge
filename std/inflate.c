// Fledge's own decompressor for gzip, zlib and raw deflate data (RFC 1950, 1951, 1952). Only the C library here.
// The reference decoder it is tested against is tests/inflate/reference.fdg.
//
// How it works: 64 bits of input are kept in `bits` (the lowest `n` of them are valid). One look-up in a table gives
// up to two literals and, when its code still fits, the length after them; a second table gives distances. fi_fast
// decodes while there is plenty of input and room, and does the same work for each entry whether it holds literals,
// a match or both, so that the processor has little to guess. fi_run does everything else one step at a time. A step
// either has all its bits or takes none, so a stream can stop at any byte of input or output and go on later.
//
// Why C: the same table decoder in plain Fledge, without checksums and limits, gives 1.28 GB/s for a log and 0.53 GB/s
// for source code in a release build on an Apple M-series Mac, this file 3.9 and 1.7, zlib 2.7 and 1.4. Fledge has no
// way yet to read 8 bytes at once from a text or to copy 16 bytes past the end of a match, and no carry-less product.
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(FI_PORTABLE) // for tests: no vector instructions
#elif defined(__aarch64__) && (defined(__APPLE__) || defined(__linux__))
#include <arm_acle.h>
#include <arm_neon.h>
#ifdef __linux__
#include <sys/auxv.h>
#endif
#define FI_PMULL 1
#elif defined(__x86_64__)
#include <cpuid.h>
#include <immintrin.h>
#define FI_CLMUL 1
#endif

// On functions that should be small rather than fast. With clang it saves 7 KB in each program and costs no time;
// GCC takes it further, and small inputs get 5 to 20% slower.
#ifdef __clang__
#define FI_SMALL __attribute__((cold))
#else
#define FI_SMALL
#endif

// fi_fast takes entries of literals alone in a step of their own. Measured: 1.1 to 1.5 times as fast on x86-64 and on
// server ARM, but slower on Apple's, where a wrong guess costs more than the steps it saves.
#ifdef FI_LITS // for tests
#elif defined(__APPLE__) && defined(__aarch64__)
#define FI_LITS 0
#else
#define FI_LITS 1
#endif

enum {
    FI_LBITS = 11, FI_LSMALL = 9, FI_DBITS = 8, FI_CBITS = 7,
    // table sizes with their second levels: the first level and at most one entry per bit pattern of the longer codes
    // of 288 and 32 symbols; fi_build checks the limit all the same
    FI_LSIZE = 2048 + 320, FI_DSIZE = 256 + 160,
    FI_NONE = 256, // where dt has 256 zeros between its levels, for rounds without a distance
    FI_WINDOW = 32768,
    // below FI_FEW bytes of input the tables are small; fi_join is worth its time once a block has taken FI_TRY bytes
    // and FI_MANY more are there
    FI_FEW = 1024, FI_TRY = 1024, FI_MANY = 3072,
    // room fi_fast needs per round: 8 literals, a match of 258 and 32 bytes written past its end; near the end of the
    // output, where it checks the room for each match, only 8 literals and the 32 bytes every round writes
    FI_OUT_MARGIN = 304, FI_TAIL_MARGIN = 40,
    FI_IN_MARGIN = 40 // 4 refills of 8 bytes, with room to spare
};

// What fi_run says. The errors from FI_HEADER on are in fi_text.
enum { FI_IN, FI_OUT, FI_END, FI_HEADER, FI_METHOD, FI_WSIZE, FI_FLAGS, FI_HCRC, FI_DICT, FI_BLOCK, FI_STORED, FI_COUNTS,
    FI_CLENS, FI_REPEAT, FI_NO_END, FI_LENS, FI_DISTS, FI_CODE, FI_DCODE, FI_FAR, FI_CHECK, FI_SIZE, FI_LIMIT, FI_CUT, FI_MEMORY };

// FI_FAR: a distance that reaches before the first byte of the member is always an error, as RFC 1951 asks. Some
// versions of zlib take it when the output is given in pieces.
static const char *const fi_text[] = { "", "", "", "incorrect header check", "unknown compression method",
    "invalid window size", "unknown header flags set", "header crc mismatch", "the data needs a preset dictionary",
    "invalid block type", "invalid stored block lengths", "too many length or distance symbols",
    "invalid code lengths set", "invalid bit length repeat", "invalid code -- missing end-of-block",
    "invalid literal/lengths set", "invalid distances set", "invalid literal/length code", "invalid distance code",
    "invalid distance too far back", "incorrect data check", "incorrect length check", "the output is over the limit",
    "the data ends too early", "out of memory" };

// Entries of the tables, 64 bits:
//   0-5    bits to take: the codes and the extra bits of the length or distance, which come last; in a second table
//          without the bits of the first one
//   8-9    how many literals (0 to 2); 16-23 the first, 24-31 the second
//   12-15  bits of the codes alone
//   32-46  the base of a length or distance, 0 without one
//   48     something else: with 49 set a second table, at entry 32-46, with 12-15 its bits; with 50 set the end of
//          the block; else a code that does not exist
//   63     no distance follows (51-62 are 0, so that e >> 52 is 2048, the size of FI_NONE entries, or 0)
#define FI_LITERAL 0x100u
#define FI_ODD ((uint64_t)1 << 48)
#define FI_SUB ((uint64_t)1 << 49)
#define FI_EOB ((uint64_t)1 << 50)
#define FI_ALONE ((uint64_t)1 << 63)

enum { S_HEAD, S_GZ_METHOD, S_GZ_TIME, S_GZ_OS, S_GZ_XLEN, S_GZ_EXTRA, S_GZ_NAME, S_GZ_COMMENT, S_GZ_HCRC, S_BLOCK,
    S_STORED_LEN, S_STORED, S_COUNTS, S_CLENS, S_LENS, S_CODES, S_EMIT, S_TRAILER, S_TRAILER_SIZE, S_DONE };

typedef struct {
    uint64_t bits;
    uint32_t n;
    uint8_t state, last, gzip, format; // format: 0 raw deflate, 1 zlib, 2 gzip, 3 gzip or zlib
    uint8_t lbits, joined;             // bits of the first level of lt; fi_join: 0 no, 1 next, 2 done
    uint32_t flags, left, dist;        // gzip header flags; bytes left of a stored block, match or field
    uint32_t lits, nlits;              // literals to write before the match
    uint32_t nlen, ndist, ncode, have;
    uint32_t check;
    uint64_t made; // bytes of this member so far
    uint8_t lens[352]; // 316 at most are used; loops below read and write a few more
    const uint64_t *lt, *dt; // the tables in use: those below or fi_fixed_lt and fi_fixed_dt
    uint64_t ltab[FI_LSIZE], dtab[FI_DSIZE + 256];
} fi_state;

// The tables of the fixed codes, made by the first thread that needs them: 0 no, 1 being made, 2 ready.
static uint64_t fi_fixed_lt[1 << FI_LSMALL], fi_fixed_dt[FI_NONE + 256];
static int fi_fixed_ready;

static inline uint64_t fi_load64(const uint8_t *p) {
    uint64_t v;
    memcpy(&v, p, 8);
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
    v = __builtin_bswap64(v);
#endif
    return v;
}

static inline void fi_store64(uint8_t *p, uint64_t v) {
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
    v = __builtin_bswap64(v);
#endif
    memcpy(p, &v, 8);
}

// ---- checksums

// c: the inner value, without the two complements
#if FI_PMULL && defined(__ARM_FEATURE_CRC32)
static uint32_t fi_crc_bytes(uint32_t c, const uint8_t *p, size_t n) {
    for (; n >= 8; n -= 8, p += 8) c = __crc32d(c, fi_load64(p));
    while (n--) c = __crc32b(c, *p++);
    return c;
}
#else
static const uint32_t fi_crc4[16] = { 0, 0x1db71064, 0x3b6e20c8, 0x26d930ac, 0x76dc4190, 0x6b6b51f4, 0x4db26158,
    0x5005713c, 0xedb88320, 0xf00f9344, 0xd6d6a3e8, 0xcb61b38c, 0x9b64c2b0, 0x86d3d2d4, 0xa00ae278, 0xbdbdf21c };
// [k][b]: byte b with k bytes after it; made by the first thread that needs it, as fi_fixed_lt is
static uint32_t fi_crc8[8][256];
static int fi_crc_ready;

static uint32_t fi_crc_bytes(uint32_t c, const uint8_t *p, size_t n) {
    int made = __atomic_load_n(&fi_crc_ready, __ATOMIC_ACQUIRE);
    if (made == 0 && __atomic_compare_exchange_n(&fi_crc_ready, &made, 1, 0, __ATOMIC_ACQUIRE, __ATOMIC_ACQUIRE)) {
        for (uint32_t b = 0; b < 256; b++) {
            uint32_t v = b >> 4 ^ fi_crc4[b & 15];
            fi_crc8[0][b] = v >> 4 ^ fi_crc4[v & 15];
        }
        for (int k = 1; k < 8; k++)
            for (uint32_t b = 0; b < 256; b++) fi_crc8[k][b] = fi_crc8[k - 1][b] >> 8 ^ fi_crc8[0][fi_crc8[k - 1][b] & 255];
        made = 2;
        __atomic_store_n(&fi_crc_ready, 2, __ATOMIC_RELEASE);
    }
    if (made != 2) { // another thread is at it
        while (n--) {
            c ^= *p++;
            c = c >> 4 ^ fi_crc4[c & 15];
            c = c >> 4 ^ fi_crc4[c & 15];
        }
        return c;
    }
    for (; n >= 8; n -= 8, p += 8) {
        uint64_t v = fi_load64(p) ^ c;
        c = fi_crc8[7][v & 255] ^ fi_crc8[6][v >> 8 & 255] ^ fi_crc8[5][v >> 16 & 255] ^ fi_crc8[4][v >> 24 & 255]
            ^ fi_crc8[3][v >> 32 & 255] ^ fi_crc8[2][v >> 40 & 255] ^ fi_crc8[1][v >> 48 & 255] ^ fi_crc8[0][v >> 56];
    }
    while (n--) c = c >> 8 ^ fi_crc8[0][(c ^ *p++) & 255];
    return c;
}
#endif

// CRC-32 by folding 128 bytes at a time, or 16 of short data, with carry-less products (Gopal et al., Intel 2009). The constants are
// x^(1024+32), x^(1024-32), x^(128+32), x^(128-32) mod P, reflected.
#if FI_PMULL
#if !defined(__ARM_FEATURE_AES) // Linux, and -march=native on macOS, which leaves out what Apple's default has
__attribute__((target("+crypto")))
#endif
static uint32_t fi_crc_fold(uint32_t c, const uint8_t *p, size_t n) {
    uint64x2_t k = { 0x1e88ef372, 0x14a7fe880 }, v[8];
#if defined(__ARM_FEATURE_SHA3)
#define FI_XOR3(a, b, c) veor3q_u64(a, b, c)
#else
#define FI_XOR3(a, b, c) veorq_u64(veorq_u64(a, b), c)
#endif
#define FI_FOLD(a, b) FI_XOR3(vreinterpretq_u64_p128(vmull_p64(vgetq_lane_u64(a, 0), vgetq_lane_u64(k, 0))), \
    vreinterpretq_u64_p128(vmull_high_p64(vreinterpretq_p64_u64(a), vreinterpretq_p64_u64(k))), b)
    int lanes = n < 128 ? 1 : 8;
    for (int i = 0; i < lanes; i++) v[i] = vreinterpretq_u64_u8(vld1q_u8(p + 16 * i));
    v[0] = veorq_u64(v[0], vsetq_lane_u64(c, vdupq_n_u64(0), 0));
    p += 16 * lanes;
    n -= (size_t)(16 * lanes);
    if (lanes == 8)
        for (; n >= 128; p += 128, n -= 128)
            for (int i = 0; i < 8; i++) v[i] = FI_FOLD(v[i], vreinterpretq_u64_u8(vld1q_u8(p + 16 * i)));
    k = (uint64x2_t){ 0x1751997d0, 0x0ccaa009e };
    for (int i = 1; i < lanes; i++) v[0] = FI_FOLD(v[0], v[i]);
    for (; n >= 16; p += 16, n -= 16) v[0] = FI_FOLD(v[0], vreinterpretq_u64_u8(vld1q_u8(p)));
    uint8_t b[16];
    vst1q_u8(b, vreinterpretq_u8_u64(v[0]));
    return fi_crc_bytes(fi_crc_bytes(0, b, 16), p, n);
#undef FI_FOLD
#undef FI_XOR3
}
static int fi_can_fold(void) {
#ifdef __linux__
    return getauxval(AT_HWCAP) >> 4 & 1; // HWCAP_PMULL
#else
    return 1;
#endif
}
#elif FI_CLMUL
__attribute__((target("pclmul,sse2")))
static uint32_t fi_crc_fold(uint32_t c, const uint8_t *p, size_t n) {
    __m128i k = _mm_set_epi64x(0x14a7fe880, 0x1e88ef372), v[8];
#define FI_FOLD(a, b) _mm_xor_si128(_mm_xor_si128(_mm_clmulepi64_si128(a, k, 0x00), _mm_clmulepi64_si128(a, k, 0x11)), b)
    int lanes = n < 128 ? 1 : 8;
    for (int i = 0; i < lanes; i++) v[i] = _mm_loadu_si128((const __m128i *)(p + 16 * i));
    v[0] = _mm_xor_si128(v[0], _mm_cvtsi32_si128((int)c));
    p += 16 * lanes;
    n -= (size_t)(16 * lanes);
    if (lanes == 8)
        for (; n >= 128; p += 128, n -= 128)
            for (int i = 0; i < 8; i++) v[i] = FI_FOLD(v[i], _mm_loadu_si128((const __m128i *)(p + 16 * i)));
    k = _mm_set_epi64x(0x0ccaa009e, 0x1751997d0);
    for (int i = 1; i < lanes; i++) v[0] = FI_FOLD(v[0], v[i]);
    for (; n >= 16; p += 16, n -= 16) v[0] = FI_FOLD(v[0], _mm_loadu_si128((const __m128i *)p));
    uint8_t b[16];
    _mm_storeu_si128((__m128i *)b, v[0]);
    return fi_crc_bytes(fi_crc_bytes(0, b, 16), p, n);
#undef FI_FOLD
}
// not __builtin_cpu_supports: it needs a part of clang's library that rustc does not link on an Intel Mac
static int fi_can_fold(void) {
    unsigned a, b, c, d;
    return __get_cpuid(1, &a, &b, &c, &d) && (c & 1u << 1); // PCLMULQDQ
}
#endif

#if FI_PMULL && defined(__ARM_FEATURE_CRC32)
#define FI_CRC_MIN 128 // below, the instruction for 8 bytes is as fast
#else
#define FI_CRC_MIN 16
#endif
static uint32_t fi_crc(uint32_t crc, const uint8_t *p, size_t n) {
#if FI_PMULL || FI_CLMUL
    if (n >= FI_CRC_MIN && fi_can_fold()) return ~fi_crc_fold(~crc, p, n);
#endif
    return ~fi_crc_bytes(~crc, p, n);
}

static uint32_t fi_adler(uint32_t adler, const uint8_t *p, size_t n) {
    uint32_t a = adler & 0xffff, b = adler >> 16;
    while (n) {
        size_t k = n < 5536 ? n : 5536; // a multiple of 32, below the 5552 bytes after which b could overflow
        n -= k;
#if defined(__ARM_FEATURE_DOTPROD) && FI_PMULL
        // 64 bytes at a time: `sum` adds the bytes, `sums` the values `sum` had before each step, and `w` the bytes
        // times their distance from the end of the step
        static const uint8_t down[64] = { 64, 63, 62, 61, 60, 59, 58, 57, 56, 55, 54, 53, 52, 51, 50, 49, 48, 47, 46, 45, 44, 43,
            42, 41, 40, 39, 38, 37, 36, 35, 34, 33, 32, 31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14,
            13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1 };
        uint8x16x4_t d = vld1q_u8_x4(down);
        uint8x16_t one = vdupq_n_u8(1);
        uint32x4_t s0 = vdupq_n_u32(0), s1 = s0, w0 = s0, w1 = s0, w2 = s0, w3 = s0, sums = s0;
        b += a * (uint32_t)(k & ~(size_t)63);
        for (; k >= 64; k -= 64, p += 64) {
            uint8x16x4_t v = vld1q_u8_x4(p);
            sums = vaddq_u32(sums, vaddq_u32(s0, s1));
            s0 = vdotq_u32(vdotq_u32(s0, v.val[0], one), v.val[1], one);
            s1 = vdotq_u32(vdotq_u32(s1, v.val[2], one), v.val[3], one);
            w0 = vdotq_u32(w0, v.val[0], d.val[0]);
            w1 = vdotq_u32(w1, v.val[1], d.val[1]);
            w2 = vdotq_u32(w2, v.val[2], d.val[2]);
            w3 = vdotq_u32(w3, v.val[3], d.val[3]);
        }
        b += 64 * vaddvq_u32(sums) + vaddvq_u32(vaddq_u32(vaddq_u32(w0, w1), vaddq_u32(w2, w3)));
        a += vaddvq_u32(vaddq_u32(s0, s1));
#endif
        for (; k >= 32; k -= 32, p += 32) { // a loop of fixed length that the C compiler turns into vector code
            uint32_t s = 0, t = 0;
            for (uint32_t i = 0; i < 32; i++) { s += p[i]; t += (32 - i) * p[i]; }
            b += 32 * a + t;
            a += s;
        }
        while (k--) { a += *p++; b += a; }
        a %= 65521;
        b %= 65521;
    }
    return b << 16 | a;
}

// ---- tables

static const uint16_t fi_lbase[29] = { 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258 };
static const uint8_t fi_lextra[29] = { 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0 };
static const uint16_t fi_dbase[30] = { 1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577 };
static const uint8_t fi_order[19] = { 16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15 };

// The entry of a symbol, without the bits of its code. kind: 0 code lengths, 1 literals and lengths, 2 distances.
static inline uint64_t fi_symbol(int kind, uint32_t s) {
    if (kind == 1) {
        if (s < 256) return FI_ALONE | s << 16 | FI_LITERAL;
        if (s == 256) return FI_ALONE | FI_ODD | FI_EOB;
        return s < 286 ? (uint64_t)fi_lbase[s - 257] << 32 | fi_lextra[s - 257] : FI_ALONE | FI_ODD;
    }
    if (kind == 2) return s < 30 ? (uint64_t)fi_dbase[s] << 32 | (s < 4 ? 0 : s / 2 - 1) : FI_ODD;
    // code lengths: how many of them as the base, and the length itself, or FI_LITERAL for the one before
    if (s < 16) return (uint64_t)1 << 32 | s << 16;
    return s == 16 ? (uint64_t)3 << 32 | 2 | FI_LITERAL : s == 17 ? (uint64_t)3 << 32 | 3 : (uint64_t)11 << 32 | 7;
}

// The code after `c` (its bits are in the order of the stream, the first one lowest) among codes of `len` bits.
static inline uint32_t fi_next(uint32_t c, uint32_t len) {
    uint32_t zeros = ~c & ((1u << len) - 1);
    if (!zeros) return 0;
    uint32_t bit = 1u << (31 - __builtin_clz(zeros));
    return (c & (bit - 1)) | bit;
}

// Fills the table t for the code lengths lens[0..count]. 0 if they do not make a complete code; a single code of
// one bit is fine for lengths and distances, and so is no code at all for distances. Second tables begin at t[end].
static FI_SMALL int fi_build(uint64_t *t, uint32_t end, uint32_t size, uint32_t root, const uint8_t *lens, uint32_t count, int kind) {
    uint32_t num[16] = { 0 }, at[16], used = 0;
    uint16_t list[320], order[320]; // the symbols that have a code; the same in the order of their codes
    for (uint32_t i = 0; i < count; i += 8) {
        uint64_t w = fi_load64(lens + i);
        if (count - i < 8) w &= ((uint64_t)1 << 8 * (count - i)) - 1;
        while (w) {
            uint32_t k = (uint32_t)__builtin_ctzll(w) >> 3;
            list[used++] = (uint16_t)(i + k);
            num[w >> 8 * k & 15]++;
            w &= ~((uint64_t)255 << 8 * k);
        }
    }
    uint32_t max = 15;
    while (max && !num[max]) max--;
    int32_t space = 1;
    for (uint32_t l = 1; l <= 15; l++) {
        space = space * 2 - (int32_t)num[l];
        if (space < 0) return 0;
    }
    if (space > 0) {
        if (max > 1 || kind == 0 || (max == 0 && kind == 1)) return 0;
        for (uint32_t i = 0; i < 1u << root; i++) t[i] = FI_ODD | 0x1001;
        if (max == 0) return 1;
        for (uint32_t i = 0; i < 1u << root; i += 2) t[i] = fi_symbol(kind, list[0]) + 0x1001;
        return 1;
    }
    at[0] = at[1] = 0;
    for (uint32_t l = 1; l < 15; l++) at[l + 1] = at[l] + num[l];
    for (uint32_t i = 0; i < used; i++) order[at[lens[list[i]]]++] = list[i];
    // codes that fit: the table grows with the length of the code, and each code is written once
    const uint16_t *o = order;
    uint32_t c = 0, full = 1;
    for (uint32_t l = 1; l <= root; l++) {
        if (full > 1 || l > 1) memcpy(t + full, t, full * sizeof *t);
        else t[0] = t[1] = 0;
        full = 1u << l;
        for (uint32_t k = num[l]; k; k--) {
            t[c] = fi_symbol(kind, *o++) + l * 0x1001;
            c = fi_next(c, l);
        }
    }
    // longer codes: a second table for each start of `root` bits
    uint32_t start = ~0u, sub = 0;
    for (uint32_t l = root + 1; l <= max; l++) {
        for (uint32_t k = num[l]; k; k--) {
            if ((c & (full - 1)) != start) {
                start = c & (full - 1);
                sub = l - root;
                int32_t room = 1 << sub;
                for (;;) { // as many bits as the codes with this start have at most
                    room -= (int32_t)(l == root + sub ? k : num[root + sub]);
                    if (room <= 0) break;
                    sub++;
                    room <<= 1;
                }
                if (end + (1u << sub) > size) return 0;
                t[start] = FI_ODD | FI_SUB | (uint64_t)end << 32 | sub << 12;
                end += 1u << sub;
            }
            uint64_t e = fi_symbol(kind, *o++) + (l - root) * 0x1001, *to = t + (t[start] >> 32 & 0x7fff);
            for (uint32_t i = c >> root; i < 1u << sub; i += 1u << (l - root)) to[i] = e;
            c = fi_next(c, l);
        }
    }
    return 1;
}

// Where the code after a literal also fits, the entry gives both: two literals, a literal and a length, or two
// literals and a length. From the top down: an entry only looks at lower ones, which still are single.
static void fi_join(uint64_t *t, uint32_t root) {
    for (uint32_t i = (1u << root) - 1; i; i--) {
        uint64_t a = t[i];
        if (!(a & FI_LITERAL)) continue;
        uint32_t len = a & 15;
        uint64_t b = t[i >> len];
        if ((b & FI_ODD) || len + (b >> 12 & 15) > root) continue;
        if (b & FI_LITERAL) {
            a += (b & 0xffff) + (b & 0xff0000) * 256;
            len += b & 15;
            b = t[i >> len];
            if ((b & (FI_ALONE | FI_ODD)) || len + (b >> 12 & 15) > root) {
                t[i] = a;
                continue;
            }
        }
        t[i] = (a ^ FI_ALONE) + b;
    }
}

// few: so little input is left that a small table is faster
static int fi_tables(fi_state *s, int few) {
    s->lbits = few ? FI_LSMALL : FI_LBITS;
    if (!fi_build(s->ltab, 1u << s->lbits, FI_LSIZE, s->lbits, s->lens, s->nlen, 1)) return FI_LENS;
    if (!fi_build(s->dtab, FI_NONE + 256, FI_DSIZE + 256, FI_DBITS, s->lens + s->nlen, s->ndist, 2)) return FI_DISTS;
    s->lt = s->ltab;
    s->dt = s->dtab;
    s->joined = 0;
    return 0;
}

static void fi_fixed(fi_state *s) {
    s->joined = 2; // no two fixed codes fit into one look-up
    s->lbits = FI_LSMALL;
    s->lt = fi_fixed_lt;
    s->dt = fi_fixed_dt;
    int made = __atomic_load_n(&fi_fixed_ready, __ATOMIC_ACQUIRE);
    if (made == 2) return;
    int mine = made == 0 && __atomic_compare_exchange_n(&fi_fixed_ready, &made, 1, 0, __ATOMIC_ACQUIRE, __ATOMIC_ACQUIRE);
    if (!mine) { // another thread is at it: make them here
        s->lt = s->ltab;
        s->dt = s->dtab;
    }
    uint8_t lens[288];
    memset(lens, 8, 144);
    memset(lens + 144, 9, 112);
    memset(lens + 256, 7, 24);
    memset(lens + 280, 8, 8);
    fi_build((uint64_t *)s->lt, 1 << FI_LSMALL, 1 << FI_LSMALL, FI_LSMALL, lens, 288, 1);
    memset(lens, 5, 32);
    fi_build((uint64_t *)s->dt, FI_NONE + 256, FI_NONE + 256, FI_DBITS, lens, 32, 2);
    if (mine) __atomic_store_n(&fi_fixed_ready, 2, __ATOMIC_RELEASE);
}

// ---- the fast loop

typedef uint8_t fi_v16 __attribute__((vector_size(16)));

// 16 bytes through a register: the two places may overlap.
static inline void fi_move16(uint8_t *to, const uint8_t *from) {
    fi_v16 v;
    memcpy(&v, from, 16);
    memcpy(to, &v, 16);
}

// the largest multiple of a distance that is at most 16
static const uint8_t fi_step[16] = { 0, 16, 16, 15, 16, 15, 12, 14, 16, 9, 10, 11, 12, 13, 14, 15 };

// Copies a match at a distance below 16: 16 bytes of the repeated pattern, then steps of whole patterns. May write up
// to 31 bytes past its end.
static inline void fi_copy_near(uint8_t *to, uint32_t dist, uint32_t len) {
    const uint8_t *from = to - dist;
    uint8_t *end = to + len;
#if FI_PMULL
    static const uint8_t order[16] = { 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15 };
    uint8x16_t at = vld1q_u8(order);
    // i % dist: take off 8, 4, 2 and 1 times the distance where it fits (else the byte wraps and stays larger)
    for (uint32_t k = 8; k; k >>= 1) at = vminq_u8(at, vsubq_u8(at, vdupq_n_u8((uint8_t)(dist * k))));
    uint8x16_t v = vqtbl1q_u8(vld1q_u8(from), at);
    uint32_t step = fi_step[dist];
    do {
        vst1q_u8(to, v);
        vst1q_u8(to + step, v);
        to += 2 * step;
    } while (to < end);
#else
    uint64_t v = fi_load64(from), w;
    if (dist < 8) { // the product puts copies of the first `dist` bytes after each other
        static const uint64_t copies[8] = { 0, 0x0101010101010101, 0x0001000100010001, 0x0001000001000001, 0x0000000100000001,
            0x0000010000000001, 0x0001000000000001, 0x0100000000000001 };
        static const uint8_t steps[8] = { 0, 8, 8, 6, 8, 5, 6, 7 };
        v = (v & (((uint64_t)1 << 8 * dist) - 1)) * copies[dist];
        uint32_t step = steps[dist];
        do {
            fi_store64(to, v);
            fi_store64(to + step, v);
            to += 2 * step;
        } while (to < end);
        return;
    }
    uint32_t more = 8 * (dist - 8);
    w = (fi_load64(from + 8) & (((uint64_t)1 << more) - 1)) | v << more;
    do { // 16 bytes of the pattern, of which `dist` count
        fi_store64(to, v);
        fi_store64(to + 8, w);
        to += dist;
    } while (to < end);
#endif
}

#define FI_REFILL() (bits |= fi_load64(in) << (n & 63), in += ~n >> 3 & 7, n |= 56)
#define FI_EXTRA(e, old) ((uint32_t)((e) >> 32 & 0x7fff) + (uint32_t)(((old) & (((uint64_t)1 << ((e) & 63)) - 1)) >> ((e) >> 12 & 15)))

#define FI_ONLY(e) (((e) & (FI_ALONE | FI_ODD)) == FI_ALONE)
#define FI_PUT(e) (out[0] = (uint8_t)((e) >> 16), out[1] = (uint8_t)((e) >> 24), out += (e) >> 8 & 3, bits >>= (e) & 63, n -= (uint32_t)(e))

// Decodes symbols while in < in_lim and out < out_lim, where at least FI_IN_MARGIN bytes of input and
// FI_OUT_MARGIN (tail: FI_TAIL_MARGIN) of room follow. 0: at a limit; 1: end of the block; -1: a match that ends too
// close to out_end is left to S_EMIT (only with tail); else an error. base: the oldest byte a distance may reach.
static inline __attribute__((always_inline)) int fi_loop(const int tail, fi_state *s, const uint8_t **pin, const uint8_t *in_lim, uint8_t **pout,
    uint8_t *out_lim, const uint8_t *out_end, const uint8_t *base) {
    const uint64_t *lt = s->lt, *dt = s->dt;
    const uint64_t mask = ((uint64_t)1 << s->lbits) - 1;
    const uint8_t *in = *pin;
    uint8_t *out = *pout;
    uint64_t bits = s->bits, old;
    uint32_t n = s->n;
    int r = 0;
    // The bits of a round decide where the next one begins, so its steps wait for each other: two look-ups, two shifts
    // and little else. The refill is not among them: a round takes at most 11 + 5 + 28 of 56 bits, and the 12 left are
    // enough to look up the next entry before the new bits are in.
    FI_REFILL();
    uint64_t e = lt[bits & mask];
    do {
        if (FI_LITS && FI_ONLY(e)) { // up to three entries of literals, each with at most 11 bits
            FI_PUT(e);
            e = lt[bits & mask];
            if (FI_ONLY(e)) {
                FI_PUT(e);
                e = lt[bits & mask];
                if (FI_ONLY(e)) {
                    FI_PUT(e);
                    e = lt[bits & mask];
                }
            }
            FI_REFILL();
        }
        if (__builtin_expect((e & FI_ODD) != 0, 0)) {
            if (e & FI_SUB) {
                uint32_t k = (uint32_t)(e >> 12 & 15);
                bits >>= s->lbits;
                n -= s->lbits;
                FI_REFILL();
                e = lt[(e >> 32 & 0x7fff) + (bits & ((1u << k) - 1))];
            }
            if (e & FI_ODD) {
                bits >>= e & 63;
                n -= (uint32_t)e;
                r = e & FI_EOB ? 1 : FI_CODE;
                break;
            }
        }
        out[0] = (uint8_t)(e >> 16);
        out[1] = (uint8_t)(e >> 24);
        out += e >> 8 & 3;
        old = bits;
        bits >>= e & 63;
        n -= (uint32_t)e; // only the lowest 6 bits of n count in this loop
        uint32_t len = FI_EXTRA(e, old);
        // without a length the distance is an entry of zeros: no bits, distance 0
        const uint64_t *from_d = (const uint64_t *)((const char *)dt + (e >> 52)); // FI_ALONE: dt + FI_NONE
        uint64_t d = from_d[bits & 255];
        if (__builtin_expect((d & FI_ODD) != 0, 0)) {
            if (d & FI_SUB) {
                bits >>= FI_DBITS;
                n -= FI_DBITS;
                d = dt[(d >> 32 & 0x7fff) + (bits & ((1u << (d >> 12 & 15)) - 1))];
            }
            if (d & FI_ODD) {
                r = FI_DCODE;
                break;
            }
        }
        old = bits;
        bits >>= d & 63;
        n -= (uint32_t)d;
        uint32_t dist = FI_EXTRA(d, old);
        if (__builtin_expect(dist > (size_t)(out - base), 0)) {
            r = FI_FAR;
            break;
        }
        e = lt[bits & mask];
        FI_REFILL();
        if (tail && __builtin_expect(len + 32 > (size_t)(out_end - out), 0)) {
            s->nlits = 0;
            s->left = len;
            s->dist = dist;
            r = -1;
            break;
        }
        if (dist >= 16 || len == 0) {
            const uint8_t *from = out - dist;
            fi_move16(out, from);
            fi_move16(out + 16, from + 16);
            if (__builtin_expect(len > 32, 0)) {
                uint8_t *to = out, *end = out + len;
                do {
                    to += 32;
                    from += 32;
                    fi_move16(to, from);
                    fi_move16(to + 16, from + 16);
                } while (to + 32 < end);
            }
        } else fi_copy_near(out, dist, len);
        out += len;
    } while (in < in_lim && out < out_lim);
    n &= 63;
    s->bits = bits & (((uint64_t)1 << n) - 1);
    s->n = n;
    *pin = in;
    *pout = out;
    return r;
}

// Two copies: checking the room costs a fifth of the speed.
static __attribute__((noinline)) int fi_fast(fi_state *s, const uint8_t **pin, const uint8_t *in_lim, uint8_t **pout, uint8_t *out_lim,
    const uint8_t *out_end, const uint8_t *base) {
    return fi_loop(0, s, pin, in_lim, pout, out_lim, out_end, base);
}
static __attribute__((noinline)) int fi_tail(fi_state *s, const uint8_t **pin, const uint8_t *in_lim, uint8_t **pout, uint8_t *out_lim,
    const uint8_t *out_end, const uint8_t *base) {
    return fi_loop(1, s, pin, in_lim, pout, out_lim, out_end, base);
}

// ---- everything else

static void fi_more(fi_state *s, const uint8_t **in, const uint8_t *end) {
    if (s->n >= 56) return;
    if (end - *in >= 8) {
        s->bits |= fi_load64(*in) << s->n;
        *in += (63 - s->n) >> 3;
        s->n |= 56;
        s->bits &= ((uint64_t)1 << s->n) - 1;
        return;
    }
    while (s->n < 56 && *in < end) {
        s->bits |= (uint64_t)*(*in)++ << s->n;
        s->n += 8;
    }
}

static void fi_start(fi_state *s, int format) {
    s->bits = 0;
    s->n = 0;
    s->format = (uint8_t)format;
    memset(s->dtab + FI_NONE, 0, 256 * sizeof *s->dtab);
    s->state = S_HEAD;
    s->made = 0;
}

#define FI_NEED(k) do { if (s->n < (k)) { fi_more(s, &in, in_end); if (s->n < (k)) { r = FI_IN; goto stop; } } } while (0)
#define FI_DROP(k) (s->bits >>= (k), s->n -= (k))
#define FI_FAIL(e) do { r = (e); goto stop; } while (0)
// a byte of the gzip header, which is in the header's checksum; -1: no input
static __attribute__((noinline)) int fi_header_byte(fi_state *s, const uint8_t **in, const uint8_t *end) {
    if (s->n < 8) fi_more(s, in, end);
    if (s->n < 8) return -1;
    uint8_t b = (uint8_t)s->bits;
    FI_DROP(8);
    s->check = fi_crc(s->check, &b, 1);
    return b;
}
#define FI_HBYTE(v) do { int b_ = fi_header_byte(s, &in, in_end); if (b_ < 0) FI_FAIL(FI_IN); (v) = (uint32_t)b_; } while (0)

static __attribute__((noinline)) void fi_sum(fi_state *s, const uint8_t *from, const uint8_t *to) {
    size_t n = (size_t)(to - from);
    s->made += n;
    if (s->format) s->check = s->gzip ? fi_crc(s->check, from, n) : fi_adler(s->check, from, n);
}

// Decodes one member (or the rest of it) from *pin to *pout. [start, *pout) is output made before, of this or an
// earlier member. FI_END: the member is complete, and whole bytes left over may be in s->bits.
static FI_SMALL int fi_run(fi_state *s, const uint8_t **pin, const uint8_t *in_end, uint8_t *start, uint8_t **pout, uint8_t *out_end) {
    const uint8_t *in = *pin;
    uint8_t *out = *pout, *summed = out;
    uint32_t v;
    int r;
    const uint8_t *base = s->made < (uint64_t)(out - start) ? out - s->made : start;
    for (;;) switch (s->state) {
    case S_HEAD:
        s->made = 0;
        base = out;
        if (s->format == 0) { s->state = S_BLOCK; break; }
        FI_NEED(16);
        v = (uint32_t)s->bits & 0xffff;
        if ((s->format & 2) && v == 0x8b1f) {
            FI_DROP(16);
            s->gzip = 1;
            s->check = fi_crc(0, (const uint8_t *)"\x1f\x8b", 2);
            s->have = 0;
            s->state = S_GZ_METHOD;
            break;
        }
        if (!(s->format & 1) || ((v & 255) << 8 | v >> 8) % 31) FI_FAIL(FI_HEADER);
        if ((v & 15) != 8) FI_FAIL(FI_METHOD);
        if ((v >> 4 & 15) > 7) FI_FAIL(FI_WSIZE);
        if (v & 0x2000) FI_FAIL(FI_DICT);
        FI_DROP(16);
        s->gzip = 0;
        s->check = 1;
        s->state = S_BLOCK;
        break;
    case S_GZ_METHOD:
        FI_NEED(16);
        if ((s->bits & 255) != 8) FI_FAIL(FI_METHOD);
        FI_HBYTE(v);
        FI_HBYTE(s->flags);
        if (s->flags & 0xe0) FI_FAIL(FI_FLAGS);
        s->left = 6; // time, extra flags, system
        s->state = S_GZ_TIME;
        // fall through
    case S_GZ_TIME:
        for (; s->left; s->left--) FI_HBYTE(v);
        s->state = S_GZ_XLEN;
        // fall through
    case S_GZ_XLEN:
        if (s->flags & 4) {
            FI_NEED(16);
            FI_HBYTE(s->left);
            FI_HBYTE(v);
            s->left |= v << 8;
        }
        s->state = S_GZ_EXTRA;
        // fall through
    case S_GZ_EXTRA:
        for (; s->left; s->left--) FI_HBYTE(v);
        s->state = S_GZ_NAME;
        // fall through
    case S_GZ_NAME:
        if (s->flags & 8) do FI_HBYTE(v); while (v);
        s->state = S_GZ_COMMENT;
        // fall through
    case S_GZ_COMMENT:
        if (s->flags & 16) do FI_HBYTE(v); while (v);
        s->state = S_GZ_HCRC;
        // fall through
    case S_GZ_HCRC:
        if (s->flags & 2) {
            FI_NEED(16);
            if ((s->bits & 0xffff) != (s->check & 0xffff)) FI_FAIL(FI_HCRC);
            FI_DROP(16);
        }
        s->check = 0;
        s->state = S_BLOCK;
        // fall through
    case S_BLOCK:
        FI_NEED(3);
        s->last = s->bits & 1;
        v = s->bits >> 1 & 3;
        FI_DROP(3);
        if (v == 3) FI_FAIL(FI_BLOCK);
        if (v == 0) {
            FI_DROP(s->n & 7);
            s->state = S_STORED_LEN;
        } else if (v == 2) {
            s->state = S_COUNTS;
        } else {
            fi_fixed(s);
            s->state = S_CODES;
        }
        break;
    case S_STORED_LEN:
        FI_NEED(32);
        s->left = (uint32_t)s->bits & 0xffff;
        if (s->left != (~(uint32_t)(s->bits >> 16) & 0xffff)) FI_FAIL(FI_STORED);
        FI_DROP(32);
        s->state = S_STORED;
        // fall through
    case S_STORED:
        while (s->left && s->n) { // bytes already taken from the input
            if (out == out_end) FI_FAIL(FI_OUT);
            *out++ = (uint8_t)s->bits;
            FI_DROP(8);
            s->left--;
        }
        while (s->left) {
            size_t k = s->left;
            if (k > (size_t)(in_end - in)) k = (size_t)(in_end - in);
            if (k > (size_t)(out_end - out)) k = (size_t)(out_end - out);
            if (!k) FI_FAIL(out == out_end ? FI_OUT : FI_IN);
            memcpy(out, in, k);
            in += k;
            out += k;
            s->left -= (uint32_t)k;
        }
        s->state = s->last ? S_TRAILER : S_BLOCK;
        break;
    case S_COUNTS:
        FI_NEED(14);
        s->nlen = (s->bits & 31) + 257;
        s->ndist = (s->bits >> 5 & 31) + 1;
        s->ncode = (s->bits >> 10 & 15) + 4;
        FI_DROP(14);
        if (s->nlen > 286 || s->ndist > 30) FI_FAIL(FI_COUNTS);
        s->have = 0;
        memset(s->lens, 0, 19);
        s->state = S_CLENS;
        // fall through
    case S_CLENS:
        for (; s->have < s->ncode; s->have++) {
            FI_NEED(3);
            s->lens[fi_order[s->have]] = s->bits & 7;
            FI_DROP(3);
        }
        if (!fi_build(s->ltab, 1u << FI_CBITS, FI_LSIZE, FI_CBITS, s->lens, 19, 0)) FI_FAIL(FI_CLENS);
        s->have = 0;
        s->state = S_LENS;
        // fall through
    case S_LENS:
        while (s->have < s->nlen + s->ndist) {
            if (s->n < 14) fi_more(s, &in, in_end);
            uint64_t e = s->ltab[s->bits & ((1u << FI_CBITS) - 1)];
            if ((e & 63) > s->n) FI_FAIL(FI_IN);
            uint32_t times = FI_EXTRA(e, s->bits), all = s->nlen + s->ndist;
            if (((e & FI_LITERAL) && !s->have) || s->have + times > all) FI_FAIL(FI_REPEAT);
            FI_DROP(e & 63);
            uint8_t x = e & FI_LITERAL ? s->lens[s->have - 1] : (uint8_t)(e >> 16), *to = s->lens + s->have;
            s->have += times;
            for (uint8_t *end = s->lens + s->have; to < end; to += 16) memset(to, x, 16);
        }
        if (!s->lens[256]) FI_FAIL(FI_NO_END);
        if ((r = fi_tables(s, in_end - in < FI_FEW))) goto stop;
        s->state = S_CODES;
        // fall through
    case S_CODES:
        for (;;) {
            if (in_end - in > FI_IN_MARGIN && out_end - out > FI_TAIL_MARGIN) {
                // checksums follow in parts that are still in the cache
                size_t part = (size_t)(out_end - out);
                int tail = part <= FI_OUT_MARGIN;
                part -= tail ? FI_TAIL_MARGIN : FI_OUT_MARGIN;
                const uint8_t *in_lim = in_end - FI_IN_MARGIN;
                if (s->joined == 0 && in_lim - in > FI_TRY + FI_MANY) {
                    in_lim = in + FI_TRY;
                    s->joined = 1;
                } else if (s->joined == 1 && in_lim - in > FI_MANY) {
                    fi_join(s->ltab, s->lbits);
                    s->joined = 2;
                }
                r = (tail ? fi_tail : fi_fast)(s, &in, in_lim, &out, out + (part < 65536 ? part : 65536), out_end, base);
                fi_sum(s, summed, out);
                summed = out;
                if (r > 1) goto stop;
                if (r == 1) {
                    s->state = s->last ? S_TRAILER : S_BLOCK;
                    break;
                }
                if (r < 0) {
                    s->state = S_EMIT;
                    break;
                }
                continue;
            }
            fi_more(s, &in, in_end);
            // k, j: bits of the first and the second look-up
            uint64_t e = s->lt[s->bits & ((1u << s->lbits) - 1)], d = 0, rest = s->bits, old;
            uint32_t k = 0, j;
            if (e & FI_SUB) {
                k = s->lbits;
                rest >>= k;
                e = s->lt[(e >> 32 & 0x7fff) + (rest & ((1u << (e >> 12 & 15)) - 1))];
            }
            k += e & 63;
            if (k > s->n) FI_FAIL(FI_IN);
            if (e & FI_ODD) {
                if (!(e & FI_EOB)) FI_FAIL(FI_CODE);
                FI_DROP(k);
                s->state = s->last ? S_TRAILER : S_BLOCK;
                break;
            }
            uint32_t len = FI_EXTRA(e, rest);
            old = rest >>= e & 63;
            if (!(e & FI_ALONE)) {
                d = s->dt[rest & ((1u << FI_DBITS) - 1)];
                j = 0;
                if (d & FI_SUB) {
                    j = FI_DBITS;
                    old >>= j;
                    d = s->dt[(d >> 32 & 0x7fff) + (old & ((1u << (d >> 12 & 15)) - 1))];
                }
                k += j + (d & 63);
                if (k > s->n) FI_FAIL(FI_IN);
                if (d & FI_ODD) FI_FAIL(FI_DCODE);
            }
            uint32_t dist = FI_EXTRA(d, old), lits = (uint32_t)(e >> 16) & 0xffff, nlits = e >> 8 & 3;
            if (dist > (size_t)(out - base) + nlits) FI_FAIL(FI_FAR);
            FI_DROP(k);
            if (nlits + len <= (size_t)(out_end - out)) {
                for (; nlits; nlits--, lits >>= 8) *out++ = (uint8_t)lits;
                for (; len; len--, out++) *out = out[-(ptrdiff_t)dist];
                continue;
            }
            s->lits = lits;
            s->nlits = nlits;
            s->left = len;
            s->dist = dist;
            s->state = S_EMIT;
            break;
        }
        break;
    case S_EMIT:
        for (; s->nlits; s->nlits--, s->lits >>= 8) {
            if (out == out_end) FI_FAIL(FI_OUT);
            *out++ = (uint8_t)s->lits;
        }
        for (; s->left; s->left--, out++) {
            if (out == out_end) FI_FAIL(FI_OUT);
            *out = out[-(ptrdiff_t)s->dist];
        }
        s->state = S_CODES;
        break;
    case S_TRAILER:
        fi_sum(s, summed, out);
        summed = out;
        FI_DROP(s->n & 7);
        if (s->format == 0) { s->state = S_DONE; break; }
        FI_NEED(32);
        v = (uint32_t)s->bits;
        if (!s->gzip) v = v >> 24 | (v >> 8 & 0xff00) | (v << 8 & 0xff0000) | v << 24;
        if (v != s->check) FI_FAIL(FI_CHECK);
        FI_DROP(32);
        s->state = s->gzip ? S_TRAILER_SIZE : S_DONE;
        break;
    case S_TRAILER_SIZE:
        FI_NEED(32);
        if ((uint32_t)s->bits != (uint32_t)s->made) FI_FAIL(FI_SIZE);
        FI_DROP(32);
        s->state = S_DONE;
        // fall through
    default: // S_DONE
        r = FI_END;
        goto stop;
    }
stop:
    if (out != summed) fi_sum(s, summed, out);
    *pin = in;
    *pout = out;
    return r;
}

// ---- for Fledge

typedef struct {
    fi_state s;
    uint64_t used, made, limit; // input and output bytes so far, over all members; the most output allowed
    int status;                 // the last answer of fi_run; an error stays
    uint8_t *buf;               // streaming: FI_WINDOW bytes of history and new output
    size_t given, end;          // buf[given..end) is not handed out yet
} fi_stream;

enum { FI_BUF = FI_WINDOW + 65536 };

// A decompressor. format: 0 raw deflate data, 1 zlib, 2 gzip, 3 gzip or zlib; limit: the most bytes it may
// give, or 0. Null if memory runs out.
void *fdg_inflate_new(int32_t format, int64_t limit) {
    fi_stream *d = malloc(sizeof *d);
    if (!d) return 0;
    fi_start(&d->s, format & 3);
    d->used = d->made = 0;
    d->limit = limit > 0 ? (uint64_t)limit : UINT64_MAX;
    d->status = FI_IN;
    d->buf = 0;
    d->given = d->end = 0;
    return d;
}

void fdg_inflate_free(void *h) {
    fi_stream *d = h;
    if (!d) return;
    free(d->buf);
    free(d);
}

// Runs over members until the input is used up, the output is full, or an error. `last`: no input follows.
static int fi_members(fi_stream *d, const uint8_t **in, const uint8_t *in_end, uint8_t *start, uint8_t **out, uint8_t *out_end, int last) {
    if (d->status > FI_END) return d->status;
    const uint8_t *in0 = *in;
    uint8_t *out0 = *out, *lim = out_end;
    if ((uint64_t)(out_end - out0) > d->limit - d->made) lim = out0 + (d->limit - d->made);
    int r;
    for (;;) {
        r = fi_run(&d->s, in, in_end, start, out, lim);
        // a whole member: another one follows if there is more data (not for raw deflate data)
        if (r != FI_END || !d->s.format || (d->s.n < 8 && *in == in_end)) break;
        d->s.state = S_HEAD;
    }
    d->used += (uint64_t)(*in - in0);
    if (r == FI_END && d->s.n) { // raw deflate data: bytes taken from the input but not used belong to what follows
        d->used -= d->s.n >> 3;
        d->s.bits = d->s.n = 0;
    }
    d->made += (uint64_t)(*out - out0);
    if (r == FI_OUT && d->made == d->limit) r = FI_LIMIT;
    if (r == FI_IN && last) r = FI_CUT;
    return d->status = r;
}

// All data at once: decodes in[0..n) into out[0..cap). 2: done. 1: out is full; call again with the same input and
// a larger out that begins with the same bytes. Else an error, see fdg_inflate_what.
int32_t fdg_inflate_all(void *h, const char *in, int64_t n, uint8_t *out, int64_t cap) {
    fi_stream *d = h;
    const uint8_t *p = (const uint8_t *)in + d->used;
    uint8_t *o = out + d->made;
    return fi_members(d, &p, (const uint8_t *)in + n, out, &o, out + cap, 1);
}

// The same into a text of exactly `size` bytes that Fledge takes without a copy (tn_module_room): for gzip data whose
// end gives the size. On any status but 2 the text is empty and fdg_inflate_status tells why; on 1 (the size was
// wrong, as with members after each other) start again with a new stream and fdg_inflate_all.
char *tn_module_room(int64_t n);
void tn_module_room_end(char *p, int64_t k);
const char *fdg_inflate_text(void *h, const char *in, int64_t n, int64_t size) {
    fi_stream *d = h;
    char *t = tn_module_room(size);
    const uint8_t *p = (const uint8_t *)in;
    uint8_t *o = (uint8_t *)t;
    int r = fi_members(d, &p, (const uint8_t *)in + n, (uint8_t *)t, &o, (uint8_t *)t + size, 1);
    tn_module_room_end(t, r == 2 ? (int64_t)d->made : 0);
    return t;
}
// The size that gzip data of one member ends with, or -1 when there is none to believe (deflate makes at most 1032
// bytes of one).
static int64_t fi_gzip_size(const char *in, int64_t n) {
    const uint8_t *p = (const uint8_t *)in;
    if (n >= 18 && p[0] == 0x1f && p[1] == 0x8b) {
        int64_t size = (int64_t)((uint32_t)p[n - 4] | (uint32_t)p[n - 3] << 8 | (uint32_t)p[n - 2] << 16 | (uint32_t)p[n - 1] << 24);
        if (size / 1032 <= n && size + size / 1000 + 64 >= n - 18) return size;
    }
    return -1;
}
int64_t fdg_inflate_exact(const char *in, int64_t n) { return fi_gzip_size(in, n); }

// Streaming with bounded memory: takes input from in[from..n) and writes at most `room` bytes to out; returns how many.
// fdg_inflate_used says how much input it has taken in all, fdg_inflate_status: 0 it wants more input, 1 more room,
// 2 the data may end here, else an error. `last`: no input follows after n.
int64_t fdg_inflate_step(void *h, const char *in, int64_t n, int64_t from, uint8_t *out, int64_t room, _Bool last) {
    fi_stream *d = h;
    const uint8_t *p = (const uint8_t *)in + from, *end = (const uint8_t *)in + n;
    int64_t wrote = 0;
    if (!d->buf && !(d->buf = malloc(FI_BUF))) {
        d->status = FI_MEMORY;
        return 0;
    }
    for (int ran = 0;; ran = 1) {
        size_t k = d->end - d->given;
        if (k > (size_t)(room - wrote)) k = (size_t)(room - wrote);
        if (k) memcpy(out + wrote, d->buf + d->given, k);
        d->given += k;
        wrote += (int64_t)k;
        if (d->given < d->end || d->status > FI_END) return wrote;
        if (ran && (d->status != FI_OUT || wrote == room)) return wrote;
        if (d->end == FI_BUF) { // keep the window
            memmove(d->buf, d->buf + FI_BUF - FI_WINDOW, FI_WINDOW);
            d->given = d->end = FI_WINDOW;
        }
        uint8_t *o = d->buf + d->end;
        fi_members(d, &p, end, d->buf, &o, d->buf + FI_BUF, last);
        d->end = (size_t)(o - d->buf);
    }
}

void *fdg_inflate_null(void) { return 0; }
_Bool fdg_inflate_is_null(void *h) { return h == 0; }
void fdg_inflate_copy(uint8_t *to, const uint8_t *from, int64_t n) {
    if (n > 0) memcpy(to, from, (size_t)n);
}
int64_t fdg_inflate_used(void *h) { return (int64_t)((fi_stream *)h)->used; }
int64_t fdg_inflate_made(void *h) { return (int64_t)((fi_stream *)h)->made; }
int32_t fdg_inflate_status(void *h) { // bytes made before an error come first
    fi_stream *d = h;
    return d->given < d->end ? FI_OUT : d->status;
}
// What a status over 2 means, in the words of zlib where it has the same error.
const char *fdg_inflate_what(int32_t status) { return fi_text[status < 0 || status > FI_MEMORY ? 0 : status]; }

// A first size for the output of fdg_inflate_all. gzip data of one member ends with its exact size; a size that
// the data cannot have (deflate makes at most 1032 bytes of one) is not believed.
int64_t fdg_inflate_guess(const char *in, int64_t n) {
    int64_t size = fi_gzip_size(in, n);
    if (size >= 0) return size;
    return n < INT64_MAX / 4 - 1024 ? n * 4 + 1024 : n;
}
