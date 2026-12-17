// Native part of the module encoding: base64, hex, UTF-8 check, numbers as bytes.
#include <stdint.h>
#include <string.h>

static const char en_b64[2][65] = {
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
};

/* Base64 of s into out (room for 4 * ((n + 2) / 3) bytes); url: URL alphabet without padding. Returns the length. */
size_t en_base64(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const char *t = en_b64[url != 0];
    size_t i = 0, o = 0;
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

/* Bytes of base64 text s into out (room for 3 * (n / 4) + 3). Padding is optional; if present it must
   make the length a multiple of 4. Returns the length, or -1 - position of the first bad byte. */
int64_t en_from_base64(const uint8_t *s, size_t n, uint8_t *out, int url) {
    const uint8_t *v = en_val[url != 0];
    size_t m = n;
    if (m && s[m - 1] == '=') { m--; if (m && s[m - 1] == '=') m--; }
    if (m < n && (n % 4 || n - m > 2)) return -1 - (int64_t)m;
    if (m % 4 == 1) return -1 - (int64_t)(m - 1);
    size_t i = 0, o = 0;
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
size_t en_hex(const uint8_t *s, size_t n, uint8_t *out) {
    static const char d[] = "0123456789abcdef";
    for (size_t i = 0; i < n; i++) { out[2 * i] = (uint8_t)d[s[i] >> 4]; out[2 * i + 1] = (uint8_t)d[s[i] & 15]; }
    return 2 * n;
}

static inline int en_digit(uint8_t c) {
    return c - '0' < 10u ? c - '0' : (c | 32) - 'a' < 6u ? (c | 32) - 'a' + 10 : -1;
}

/* Bytes of hex text into out (room for n / 2). Returns the length, or -1 - position of the first bad byte
   (n, for a missing last digit). */
int64_t en_from_hex(const uint8_t *s, size_t n, uint8_t *out) {
    size_t i = 0;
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
int en_is_utf8(const uint8_t *s, size_t n) {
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

/* The size bytes at s as an unsigned number, lowest byte first unless big. */
uint64_t en_get(const uint8_t *s, int size, int big) {
    uint64_t v = 0;
    for (int i = 0; i < size; i++) v |= (uint64_t)s[big ? size - 1 - i : i] << (8 * i);
    return v;
}
/* The low size bytes of v into out. */
void en_put(uint8_t *out, uint64_t v, int size, int big) {
    for (int i = 0; i < size; i++) out[big ? size - 1 - i : i] = (uint8_t)(v >> (8 * i));
}
double en_f32_from_bits(uint32_t b) { float f; memcpy(&f, &b, 4); return f; }
double en_f64_from_bits(uint64_t b) { double f; memcpy(&f, &b, 8); return f; }
uint32_t en_f32_bits(double x) { float f = (float)x; uint32_t b; memcpy(&b, &f, 4); return b; }
uint64_t en_f64_bits(double x) { uint64_t b; memcpy(&b, &x, 8); return b; }
