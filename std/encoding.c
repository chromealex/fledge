// C side of the standard module `encoding` (std/encoding.fdg): base64, hex, the UTF-8 check, float bits.
// Results go through a buffer of the thread; std/encoding.fdg copies them into a str at once.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
// fdg: inline
// Copied into each unit of a release build that may call it (src/inline.rs); its state is in one place.
#if defined(FDG_HOME)
#define FDG_SHARED
#elif defined(TN_UNIT)
#define FDG_SHARED extern
#else
#define FDG_SHARED static
#endif
// The level of vector code from the runtime (src/runtime.c, "simd"): tn_simd() when pasted after it in release
// builds, tn_simd_get() otherwise. The vector routines are below en_val.
#if defined(TN_SIMD_H)
#define en_simd tn_simd
#else
int tn_simd_get(void);
#define en_simd tn_simd_get
#if defined(__aarch64__) || defined(_M_ARM64)
#include <arm_neon.h>
#define TN_NEON 1
#elif defined(__x86_64__) || defined(_M_X64)
#include <immintrin.h>
#define TN_X86 1
#define TN_AVX2 __attribute__((target("avx2")))
#endif
#endif

static const char en_b64[2][65] = {
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
};

static size_t en_base64_v(const uint8_t *s, size_t n, uint8_t *out, int url);

/* Base64 of s into out (room for 4 * ((n + 2) / 3) bytes); url: URL alphabet without padding. Returns the length. */
static size_t en_base64(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const char *t = en_b64[url != 0];
    size_t i = en_simd() ? en_base64_v(s, n, out, url) : 0, o = i / 3 * 4;
    for (; i + 3 <= n; i += 3) {
        uint32_t v = (uint32_t)s[i] << 16 | (uint32_t)s[i + 1] << 8 | s[i + 2];
        out[o] = (uint8_t)t[v >> 18]; out[o + 1] = (uint8_t)t[v >> 12 & 63];
        out[o + 2] = (uint8_t)t[v >> 6 & 63]; out[o + 3] = (uint8_t)t[v & 63];
        o += 4;
    }
    if (n - i) {
        uint32_t v = (uint32_t)s[i] << 16 | (n - i == 2 ? (uint32_t)s[i + 1] << 8 : 0);
        out[o++] = (uint8_t)t[v >> 18];
        out[o++] = (uint8_t)t[v >> 12 & 63];
        if (n - i == 2) out[o++] = (uint8_t)t[v >> 6 & 63];
        else if (!url) out[o++] = '=';
        if (!url) out[o++] = '=';
    }
    return o;
}

/* Value of each byte in the two alphabets, 255 if it is not in it. */
static const uint8_t en_val[2][256] = {{
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,62,255,255,255,63,52,53,54,55,56,57,58,59,60,61,255,255,255,255,255,255,
    255,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,255,255,255,255,255,
    255,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255}, {
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,62,255,255,52,53,54,55,56,57,58,59,60,61,255,255,255,255,255,255,
    255,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,255,255,255,255,63,
    255,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255}};

// ---- Vector code (ARM64 NEON; x86-64 SSE2, and AVX2 when the processor has it) for the bulk of each loop
// above; plain C does the rest and finds errors. The level comes from the runtime (src/runtime.c, "simd"):
// tn_simd() when pasted after it in release builds, tn_simd_get() otherwise; FLEDGE_NO_ASM=1 turns it off.
// tests/asm.sh compares each routine with the C version on random input.

#if defined(TN_NEON)
/* 48 bytes into 64 letters at a time: vld3 splits the bytes by place in their group of three, vst4 joins the letters. */
static size_t en_base64_v(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const uint8x16x4_t t = vld1q_u8_x4((const uint8_t *)en_b64[url != 0]);
    const uint8x16_t m3 = vdupq_n_u8(3), m15 = vdupq_n_u8(15), m63 = vdupq_n_u8(63);
    size_t i = 0;
    for (; i + 48 <= n; i += 48) {
        uint8x16x3_t v = vld3q_u8(s + i);
        uint8x16x4_t o;
        o.val[0] = vqtbl4q_u8(t, vshrq_n_u8(v.val[0], 2));
        o.val[1] = vqtbl4q_u8(t, vorrq_u8(vshlq_n_u8(vandq_u8(v.val[0], m3), 4), vshrq_n_u8(v.val[1], 4)));
        o.val[2] = vqtbl4q_u8(t, vorrq_u8(vshlq_n_u8(vandq_u8(v.val[1], m15), 2), vshrq_n_u8(v.val[2], 6)));
        o.val[3] = vqtbl4q_u8(t, vandq_u8(v.val[2], m63));
        vst4q_u8(out + i / 3 * 4, o);
    }
    return i;
}
/* 64 letters into 48 bytes at a time; stops before a group with a byte outside the alphabet. */
static size_t en_from_base64_v(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const uint8_t *val = en_val[url != 0];
    const uint8x16x4_t lo = vld1q_u8_x4(val), hi = vld1q_u8_x4(val + 64);
    const uint8x16_t k64 = vdupq_n_u8(64);
    size_t i = 0;
    for (; i + 64 <= n; i += 64) {
        uint8x16x4_t c = vld4q_u8(s + i), v;
        uint8x16_t bad = vdupq_n_u8(0);
        for (int k = 0; k < 4; k++) {
            // letters 0-63 from lo, 64-127 from hi; 255 marks a bad one, and so does the high bit of the letter
            v.val[k] = vqtbx4q_u8(vqtbl4q_u8(lo, c.val[k]), hi, vsubq_u8(c.val[k], k64));
            bad = vorrq_u8(bad, vorrq_u8(v.val[k], c.val[k]));
        }
        if (vmaxvq_u8(bad) & 0x80) break;
        uint8x16x3_t o;
        o.val[0] = vorrq_u8(vshlq_n_u8(v.val[0], 2), vshrq_n_u8(v.val[1], 4));
        o.val[1] = vorrq_u8(vshlq_n_u8(v.val[1], 4), vshrq_n_u8(v.val[2], 2));
        o.val[2] = vorrq_u8(vshlq_n_u8(v.val[2], 6), v.val[3]);
        vst3q_u8(out + i / 4 * 3, o);
    }
    return i;
}
/* 16 bytes into 32 digits at a time. */
static size_t en_hex_v(const uint8_t *s, size_t n, uint8_t *out) {
    const uint8x16_t t = vld1q_u8((const uint8_t *)"0123456789abcdef"), m15 = vdupq_n_u8(15);
    size_t i = 0;
    for (; i + 16 <= n; i += 16) {
        uint8x16_t v = vld1q_u8(s + i);
        uint8x16x2_t o = {{vqtbl1q_u8(t, vshrq_n_u8(v, 4)), vqtbl1q_u8(t, vandq_u8(v, m15))}};
        vst2q_u8(out + 2 * i, o);
    }
    return i;
}
/* The values of 16 hex digits; bad gets 0xff where a byte is no digit. */
static inline uint8x16_t en_digits_v(uint8x16_t c, uint8x16_t *bad) {
    uint8x16_t d = vsubq_u8(c, vdupq_n_u8('0')), l = vsubq_u8(vorrq_u8(c, vdupq_n_u8(32)), vdupq_n_u8('a'));
    uint8x16_t isd = vcltq_u8(d, vdupq_n_u8(10)), isl = vcltq_u8(l, vdupq_n_u8(6));
    *bad = vorrq_u8(*bad, vmvnq_u8(vorrq_u8(isd, isl)));
    return vbslq_u8(isd, d, vaddq_u8(l, vdupq_n_u8(10)));
}
/* 32 digits into 16 bytes at a time; stops before a group with a byte that is no digit. */
static size_t en_from_hex_v(const uint8_t *s, size_t n, uint8_t *out) {
    size_t i = 0;
    for (; i + 32 <= n; i += 32) {
        uint8x16x2_t c = vld2q_u8(s + i);
        uint8x16_t bad = vdupq_n_u8(0);
        uint8x16_t a = en_digits_v(c.val[0], &bad), b = en_digits_v(c.val[1], &bad);
        if (vmaxvq_u8(bad)) break;
        vst1q_u8(out + i / 2, vorrq_u8(vshlq_n_u8(a, 4), b));
    }
    return i;
}
#elif defined(TN_X86)
/* 24 bytes into 32 letters at a time (AVX2; W. Mula and D. Lemire, "Faster Base64 Encoding and Decoding using AVX2
   Instructions"): bytes to 6-bit numbers with shuffles and multiplies, numbers to letters by adding an offset per range. */
TN_AVX2 static size_t en_base64_avx2(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const __m256i shuf = _mm256_setr_epi8(1, 0, 2, 1, 4, 3, 5, 4, 7, 6, 8, 7, 10, 9, 11, 10, 1, 0, 2, 1, 4, 3, 5, 4, 7, 6, 8, 7, 10, 9, 11, 10);
    const char c62 = url ? '-' : '+', c63 = url ? '_' : '/';
    const __m256i shift = _mm256_setr_epi8('a' - 26, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52,
        (char)(c62 - 62), (char)(c63 - 63), 'A', 0, 0, 'a' - 26, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52, '0' - 52,
        '0' - 52, (char)(c62 - 62), (char)(c63 - 63), 'A', 0, 0);
    size_t i = 0, o = 0;
    for (; i + 28 <= n; i += 24, o += 32) {
        __m256i v = _mm256_inserti128_si256(_mm256_castsi128_si256(_mm_loadu_si128((const __m128i *)(s + i))), _mm_loadu_si128((const __m128i *)(s + i + 12)), 1);
        v = _mm256_shuffle_epi8(v, shuf);
        __m256i a = _mm256_mulhi_epu16(_mm256_and_si256(v, _mm256_set1_epi32(0x0fc0fc00)), _mm256_set1_epi32(0x04000040));
        __m256i b = _mm256_mullo_epi16(_mm256_and_si256(v, _mm256_set1_epi32(0x003f03f0)), _mm256_set1_epi32(0x01000010));
        __m256i x = _mm256_or_si256(a, b); // numbers 0-63
        __m256i r = _mm256_subs_epu8(x, _mm256_set1_epi8(51)); // 0 for 0-51, 1-12 for 52-63
        r = _mm256_or_si256(r, _mm256_and_si256(_mm256_cmpgt_epi8(_mm256_set1_epi8(26), x), _mm256_set1_epi8(13)));
        _mm256_storeu_si256((__m256i *)(out + o), _mm256_add_epi8(x, _mm256_shuffle_epi8(shift, r)));
    }
    return i;
}
static inline TN_AVX2 __m256i en_in_avx2(__m256i c, char lo, char hi) {
    return _mm256_and_si256(_mm256_cmpgt_epi8(c, _mm256_set1_epi8((char)(lo - 1))), _mm256_cmpgt_epi8(_mm256_set1_epi8((char)(hi + 1)), c));
}
/* 32 letters into 24 bytes at a time; stops before a group with a byte outside the alphabet. */
TN_AVX2 static size_t en_from_base64_avx2(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const char c62 = url ? '-' : '+', c63 = url ? '_' : '/';
    const __m256i pack = _mm256_setr_epi8(2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, -1, -1, -1, -1, 2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, -1, -1, -1, -1);
    size_t i = 0, o = 0;
    for (; i + 32 <= n; i += 32, o += 24) {
        __m256i c = _mm256_loadu_si256((const __m256i *)(s + i));
        __m256i up = en_in_avx2(c, 'A', 'Z'), lw = en_in_avx2(c, 'a', 'z'), dg = en_in_avx2(c, '0', '9');
        __m256i p62 = _mm256_cmpeq_epi8(c, _mm256_set1_epi8(c62)), p63 = _mm256_cmpeq_epi8(c, _mm256_set1_epi8(c63));
        __m256i ok = _mm256_or_si256(_mm256_or_si256(up, lw), _mm256_or_si256(dg, _mm256_or_si256(p62, p63)));
        if ((uint32_t)_mm256_movemask_epi8(ok) != 0xffffffffu) break;
        __m256i v = _mm256_and_si256(up, _mm256_sub_epi8(c, _mm256_set1_epi8('A')));
        v = _mm256_or_si256(v, _mm256_and_si256(lw, _mm256_sub_epi8(c, _mm256_set1_epi8('a' - 26))));
        v = _mm256_or_si256(v, _mm256_and_si256(dg, _mm256_add_epi8(c, _mm256_set1_epi8(52 - '0'))));
        v = _mm256_or_si256(v, _mm256_or_si256(_mm256_and_si256(p62, _mm256_set1_epi8(62)), _mm256_and_si256(p63, _mm256_set1_epi8(63))));
        v = _mm256_maddubs_epi16(v, _mm256_set1_epi32(0x01400140)); // a * 64 + b in 16 bits
        v = _mm256_madd_epi16(v, _mm256_set1_epi32(0x00011000));    // ab * 4096 + cd in 32 bits
        v = _mm256_shuffle_epi8(v, pack);                             // 12 bytes in each half
        v = _mm256_permutevar8x32_epi32(v, _mm256_setr_epi32(0, 1, 2, 4, 5, 6, 7, 7));
        _mm_storeu_si128((__m128i *)(out + o), _mm256_castsi256_si128(v));
        _mm_storel_epi64((__m128i *)(out + o + 16), _mm256_extracti128_si256(v, 1));
    }
    return i;
}
static size_t en_base64_v(const uint8_t *s, size_t n, uint8_t *out, int url) { return en_simd() >= 2 ? en_base64_avx2(s, n, out, url) : 0; }
static size_t en_from_base64_v(const uint8_t *s, size_t n, uint8_t *out, int url) { return en_simd() >= 2 ? en_from_base64_avx2(s, n, out, url) : 0; }
/* 16 bytes into 32 digits at a time (SSE2): digit = nibble + '0', and 39 more above 9. */
static inline __m128i en_hexdig_sse2(__m128i x) {
    return _mm_add_epi8(_mm_add_epi8(x, _mm_set1_epi8('0')), _mm_and_si128(_mm_cmpgt_epi8(x, _mm_set1_epi8(9)), _mm_set1_epi8(39)));
}
static size_t en_hex_v(const uint8_t *s, size_t n, uint8_t *out) {
    const __m128i m15 = _mm_set1_epi8(15);
    size_t i = 0;
    for (; i + 16 <= n; i += 16) {
        __m128i v = _mm_loadu_si128((const __m128i *)(s + i));
        __m128i h = en_hexdig_sse2(_mm_and_si128(_mm_srli_epi16(v, 4), m15)), l = en_hexdig_sse2(_mm_and_si128(v, m15));
        _mm_storeu_si128((__m128i *)(out + 2 * i), _mm_unpacklo_epi8(h, l));
        _mm_storeu_si128((__m128i *)(out + 2 * i + 16), _mm_unpackhi_epi8(h, l));
    }
    return i;
}
/* The values of 16 hex digits; ok gets 0 where a byte is no digit. */
static inline __m128i en_digits_sse2(__m128i c, __m128i *ok) {
    __m128i d = _mm_sub_epi8(c, _mm_set1_epi8('0')), l = _mm_sub_epi8(_mm_or_si128(c, _mm_set1_epi8(32)), _mm_set1_epi8('a'));
    __m128i isd = _mm_cmpeq_epi8(_mm_min_epu8(d, _mm_set1_epi8(9)), d), isl = _mm_cmpeq_epi8(_mm_min_epu8(l, _mm_set1_epi8(5)), l);
    *ok = _mm_and_si128(*ok, _mm_or_si128(isd, isl));
    return _mm_or_si128(_mm_and_si128(isd, d), _mm_and_si128(isl, _mm_add_epi8(l, _mm_set1_epi8(10))));
}
/* 32 digits into 16 bytes at a time; stops before a group with a byte that is no digit. */
static size_t en_from_hex_v(const uint8_t *s, size_t n, uint8_t *out) {
    const __m128i lo8 = _mm_set1_epi16(0xff);
    size_t i = 0;
    for (; i + 32 <= n; i += 32) {
        __m128i a = _mm_loadu_si128((const __m128i *)(s + i)), b = _mm_loadu_si128((const __m128i *)(s + i + 16));
        __m128i ok = _mm_set1_epi8(-1);
        __m128i hi = en_digits_sse2(_mm_packus_epi16(_mm_and_si128(a, lo8), _mm_and_si128(b, lo8)), &ok);
        __m128i lo = en_digits_sse2(_mm_packus_epi16(_mm_srli_epi16(a, 8), _mm_srli_epi16(b, 8)), &ok);
        if (_mm_movemask_epi8(ok) != 0xffff) break;
        _mm_storeu_si128((__m128i *)(out + i / 2), _mm_or_si128(_mm_slli_epi16(hi, 4), lo));
    }
    return i;
}
#else
static size_t en_base64_v(const uint8_t *s, size_t n, uint8_t *out, int url) { (void)s; (void)n; (void)out; (void)url; return 0; }
static size_t en_from_base64_v(const uint8_t *s, size_t n, uint8_t *out, int url) { (void)s; (void)n; (void)out; (void)url; return 0; }
static size_t en_hex_v(const uint8_t *s, size_t n, uint8_t *out) { (void)s; (void)n; (void)out; return 0; }
static size_t en_from_hex_v(const uint8_t *s, size_t n, uint8_t *out) { (void)s; (void)n; (void)out; return 0; }
#endif

/* Bytes of base64 text s into out (room for 3 * (n / 4) + 3). Padding is optional; if present it must
   make the length a multiple of 4. Returns the length, or -1 - position of the first bad byte. */
static int64_t en_from_base64(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const uint8_t *v = en_val[url != 0];
    size_t m = n;
    if (m && s[m - 1] == '=') { m--; if (m && s[m - 1] == '=') m--; }
    if (m < n && (n % 4 || n - m > 2)) return -1 - (int64_t)m;
    if (m % 4 == 1) return -1 - (int64_t)(m - 1);
    size_t i = en_simd() ? en_from_base64_v(s, m, out, url) : 0, o = i / 4 * 3;
    for (; i + 4 <= m; i += 4) {
        uint32_t a = v[s[i]], b = v[s[i + 1]], c = v[s[i + 2]], d = v[s[i + 3]];
        if ((a | b | c | d) > 63) {
            while (v[s[i]] < 64) i++;
            return -1 - (int64_t)i;
        }
        uint32_t x = a << 18 | b << 12 | c << 6 | d;
        out[o] = (uint8_t)(x >> 16); out[o + 1] = (uint8_t)(x >> 8); out[o + 2] = (uint8_t)x;
        o += 3;
    }
    uint32_t x = 0;
    size_t k = m - i;
    for (size_t j = 0; j < k; j++) {
        if (v[s[i + j]] > 63) return -1 - (int64_t)(i + j);
        x |= (uint32_t)v[s[i + j]] << (18 - 6 * j);
    }
    if (k >= 2) out[o++] = (uint8_t)(x >> 16);
    if (k == 3) out[o++] = (uint8_t)(x >> 8);
    return (int64_t)o;
}

/* Hex of s into out (room for 2 * n). */
static size_t en_hex(const uint8_t *s, size_t n, uint8_t *out) {
    static const char d[] = "0123456789abcdef";
    for (size_t i = en_simd() ? en_hex_v(s, n, out) : 0; i < n; i++) { out[2 * i] = (uint8_t)d[s[i] >> 4]; out[2 * i + 1] = (uint8_t)d[s[i] & 15]; }
    return 2 * n;
}

static inline int en_digit(uint8_t c) {
    return c - '0' < 10u ? c - '0' : (c | 32) - 'a' < 6u ? (c | 32) - 'a' + 10 : -1;
}

/* Bytes of hex text into out (room for n / 2). Returns the length, or -1 - position of the first bad byte
   (n, for a missing last digit). */
static int64_t en_from_hex(const uint8_t *s, size_t n, uint8_t *out) {
    size_t i = en_simd() ? en_from_hex_v(s, n, out) : 0;
    for (; i + 1 < n; i += 2) {
        int a = en_digit(s[i]), b = en_digit(s[i + 1]);
        if (a < 0) return -1 - (int64_t)i;
        if (b < 0) return -2 - (int64_t)i;
        out[i / 2] = (uint8_t)(a << 4 | b);
    }
    if (i < n) return en_digit(s[i]) < 0 ? -1 - (int64_t)i : -1 - (int64_t)n;
    return (int64_t)(n / 2);
}

/* Whether s is valid UTF-8: shortest forms, no surrogates, nothing above U+10FFFF. */
static int en_is_utf8(const uint8_t *s, size_t n) {
    size_t i = 0;
    while (i < n) {
        if (i + 16 <= n) {
            uint64_t a, b;
            memcpy(&a, s + i, 8); memcpy(&b, s + i + 8, 8);
            if (!((a | b) & 0x8080808080808080ull)) { i += 16; continue; }
        }
        uint8_t c = s[i];
        if (c < 0x80) { i++; continue; }
        int k = c >= 0xc2 && c <= 0xdf ? 2 : (c & 0xf0) == 0xe0 ? 3 : c >= 0xf0 && c <= 0xf4 ? 4 : 0;
        if (!k || (size_t)k > n - i) return 0;
        for (int j = 1; j < k; j++) if ((s[i + j] & 0xc0) != 0x80) return 0;
        if ((c == 0xe0 && s[i + 1] < 0xa0) || (c == 0xed && s[i + 1] > 0x9f) || (c == 0xf0 && s[i + 1] < 0x90) || (c == 0xf4 && s[i + 1] > 0x8f)) return 0;
        i += (size_t)k;
    }
    return 1;
}

FDG_SHARED __thread uint8_t *en_buf;
FDG_SHARED __thread size_t en_cap;

/* The buffer, with room for n bytes and a zero byte. A big one is given back when much less is needed. */
static uint8_t *en_room(size_t n) {
    if (n + 1 > en_cap || (en_cap > (1u << 20) && n + 1 < en_cap / 4)) {
        free(en_buf);
        en_cap = n + 1 > 256 ? n + 1 : 256;
        en_buf = malloc(en_cap);
        if (!en_buf) abort();
    }
    return en_buf;
}

const char *fdg_encoding_base64(const char *s, int64_t n, int32_t url) {
    uint8_t *o = en_room(4 * ((size_t)n / 3 + 1));
    o[en_base64((const uint8_t *)s, (size_t)n, o, url)] = 0;
    return (const char *)o;
}
const char *fdg_encoding_hex(const char *s, int64_t n) {
    uint8_t *o = en_room(2 * (size_t)n);
    o[en_hex((const uint8_t *)s, (size_t)n, o)] = 0;
    return (const char *)o;
}
/* The bytes go to the buffer, which fdg_encoding_part then gives out; the result is their number or -1 - position of an error. */
int64_t fdg_encoding_from_base64(const char *s, int64_t n, int32_t url) {
    uint8_t *o = en_room(3 * ((size_t)n / 4) + 3);
    int64_t k = en_from_base64((const uint8_t *)s, (size_t)n, o, url);
    if (k >= 0) o[k] = 0;
    return k;
}
int64_t fdg_encoding_from_hex(const char *s, int64_t n) {
    uint8_t *o = en_room((size_t)n / 2);
    int64_t k = en_from_hex((const uint8_t *)s, (size_t)n, o);
    if (k >= 0) o[k] = 0;
    return k;
}
/* The first n bytes of the buffer, at most all, into the items of a [u8], which Fledge then turns into a str. */
void fdg_encoding_take(uint8_t *out, int64_t n) {
    if (n > 0 && en_cap) memcpy(out, en_buf, (size_t)n < en_cap ? (size_t)n : en_cap);
}

/* Numbers as bytes, size 1 to 8, lowest byte first or (big) last; Fledge has checked the place. */
void fdg_encoding_put(uint8_t *b, int64_t at, uint64_t x, int32_t size, int32_t big) {
    for (int32_t i = 0; i < size; i++) b[at + i] = (uint8_t)(x >> 8 * (big ? size - 1 - i : i));
}
uint64_t fdg_encoding_get(const char *s, int64_t n, int64_t at, int32_t size, _Bool big) {
    (void)n;
    const uint8_t *p = (const uint8_t *)s + at;
    uint64_t v = 0;
    for (int32_t i = 0; i < size; i++) v |= (uint64_t)p[i] << 8 * (big ? size - 1 - i : i);
    return v;
}
_Bool fdg_encoding_is_utf8(const char *s, int64_t n) { return en_is_utf8((const uint8_t *)s, (size_t)n); }

double fdg_encoding_f32_from(uint64_t b) { uint32_t u = (uint32_t)b; float f; memcpy(&f, &u, 4); return f; }
double fdg_encoding_f64_from(uint64_t b) { double f; memcpy(&f, &b, 8); return f; }
// every NaN gives the same bits (spec/numbers.md)
uint64_t fdg_encoding_f32_bits(double x) { float f = (float)x; uint32_t b; memcpy(&b, &f, 4); return x != x ? 0x7fc00000u : b; }
uint64_t fdg_encoding_f64_bits(double x) { uint64_t b; memcpy(&b, &x, 8); return x != x ? 0x7ff8000000000000ull : b; }
