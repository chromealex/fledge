// C side of the standard module `json` (std/json.fdg): the text that json.write and json.pretty make. It grows in
// blocks, so nothing is copied while it grows, and goes into one text at the end. Only the C library here.
// fdg: inline
#ifndef _GNU_SOURCE
#define _GNU_SOURCE // MAP_ANONYMOUS
#endif
#if defined(__APPLE__) && !defined(_DARWIN_C_SOURCE)
#define _DARWIN_C_SOURCE
#endif
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#if !defined(_WIN32) && !defined(__wasi__) && !defined(__EMSCRIPTEN__) // big blocks from mmap, given back at once
#define JS_MAP 1
#include <sys/mman.h>
#endif

void tn_panic(int64_t code, int64_t line, int64_t a, int64_t b);
char *tn_module_room(int64_t n);
void tn_module_room_end(char *p, int64_t k);

enum { JS_FIRST = 480, JS_MOST = 1 << 18, JS_PIECE = 1024 };
typedef struct js_block {
    struct js_block *next;
    size_t len, cap, mapped; // mapped: the size of its pages, 0 from malloc
    char d[];
} js_block;
typedef struct {
    char *p, *end; // the free part of the last block
    js_block *first, *last;
    int64_t full; // the bytes in the blocks before the last
} js_out;

// Large blocks have pages of their own, which go back to the system when json.write copies them into its text:
// memory from malloc would stay with the process, and the text would need as much again.
static js_block *js_new(size_t cap) {
    js_block *b;
    size_t mapped = 0;
#ifdef JS_MAP
    if (cap >= JS_MOST) {
        mapped = (sizeof *b + cap + 16383) & ~(size_t)16383;
        b = mmap(0, mapped, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (b == MAP_FAILED) b = 0;
    } else
#endif
        b = malloc(sizeof *b + cap);
    if (!b) tn_panic(10, 0, 0, 0);
    b->mapped = mapped;
    b->next = 0;
    b->len = 0;
    b->cap = cap;
    return b;
}
void *fdg_json_out(void) {
    js_out *o = malloc(sizeof *o);
    if (!o) tn_panic(10, 0, 0, 0);
    o->first = o->last = js_new(JS_FIRST);
    o->p = o->last->d;
    o->end = o->p + JS_FIRST;
    o->full = 0;
    return o;
}
static void js_free(js_block *b) {
#ifdef JS_MAP
    if (b->mapped) { munmap(b, b->mapped); return; }
#endif
    free(b);
}
__attribute__((noinline)) static void js_grow(js_out *o, size_t n) {
    js_block *l = o->last;
    size_t cap = l->cap * 2 < JS_MOST ? l->cap * 2 : JS_MOST;
    js_block *b = js_new(cap > n ? cap : n);
    l->len = (size_t)(o->p - l->d);
    o->full += (int64_t)l->len;
    l->next = o->last = b;
    o->p = b->d;
    o->end = b->d + b->cap;
}
// Room for n more bytes in one block.
static inline void js_room(js_out *o, size_t n) {
    if (__builtin_expect((size_t)(o->end - o->p) < n, 0)) js_grow(o, n);
}
static inline void js_raw(js_out *o, const char *s, size_t n) {
    js_room(o, n);
    memcpy(o->p, s, n);
    o->p += n;
}
void fdg_json_raw(js_out *o, const char *s, int64_t n) { js_raw(o, s, (size_t)n); }

static inline uint64_t js_load(const char *s) {
    uint64_t w;
    memcpy(&w, s, 8);
    return w;
}
// Not 0 if a byte of w is below 32, a quote or a backslash. It may also say so for a byte after such a one (the
// subtraction borrows), never for a word without any.
static inline uint64_t js_special(uint64_t w) {
    const uint64_t one = 0x0101010101010101u;
    uint64_t q = w ^ one * '"', b = w ^ one * '\\';
    return (((w - one * 32) & ~w) | ((q - one) & ~q) | ((b - one) & ~b)) & one * 128;
}
static char *js_escape(char *p, unsigned char c) {
    static const char hex[] = "0123456789abcdef";
    *p++ = '\\';
    switch (c) {
    case '"': case '\\': *p++ = (char)c; break;
    case '\n': *p++ = 'n'; break;
    case '\t': *p++ = 't'; break;
    case '\r': *p++ = 'r'; break;
    default:
        memcpy(p, "u00", 3);
        p[3] = hex[c >> 4];
        p[4] = hex[c & 15];
        p += 5;
    }
    return p;
}
// s in quotes, with escapes.
static void js_quoted(js_out *o, const char *s, size_t n) {
    js_room(o, 1);
    *o->p++ = '"';
    while (n) { // pieces, so that there is room for escapes all through a piece
        size_t k = n < JS_PIECE ? n : JS_PIECE, i = 0;
        js_room(o, k * 6);
        char *p = o->p;
        while (i + 8 <= k) {
            uint64_t w = js_load(s + i);
            if (js_special(w)) {
                for (size_t e = i + 8; i < e; i++) {
                    unsigned char c = (unsigned char)s[i];
                    if (c < 32 || c == '"' || c == '\\') p = js_escape(p, c);
                    else *p++ = (char)c;
                }
                continue;
            }
            memcpy(p, &w, 8);
            p += 8;
            i += 8;
        }
        for (; i < k; i++) {
            unsigned char c = (unsigned char)s[i];
            if (c < 32 || c == '"' || c == '\\') p = js_escape(p, c);
            else *p++ = (char)c;
        }
        o->p = p;
        s += k;
        n -= k;
    }
    js_room(o, 1);
    *o->p++ = '"';
}
void fdg_json_text(js_out *o, const char *s, int64_t n) { js_quoted(o, s, (size_t)n); }

void fdg_json_int(js_out *o, int64_t x) {
    char t[20];
    int k = 20;
    uint64_t u = x < 0 ? 0 - (uint64_t)x : (uint64_t)x;
    do t[--k] = (char)('0' + u % 10); while (u /= 10);
    js_room(o, 21);
    if (x < 0) *o->p++ = '-';
    memcpy(o->p, t + k, (size_t)(20 - k));
    o->p += 20 - k;
}

// A new line with two spaces for each level, when indent is not -1 (one line).
static inline void js_line(js_out *o, int32_t indent) {
    if (indent < 0) return;
    size_t n = (size_t)indent * 2;
    js_room(o, n + 1);
    *o->p++ = '\n';
    memset(o->p, ' ', n);
    o->p += n;
}
// Before item i of an array.
static inline void js_item(js_out *o, int32_t indent, int32_t i) {
    if (i > 0) js_raw(o, ",", 1);
    if (indent >= 0) js_line(o, indent + 1);
}
void fdg_json_item(js_out *o, int32_t indent, int32_t i) { js_item(o, indent, i); }
// Before value i of an object: its key.
void fdg_json_field(js_out *o, int32_t indent, int32_t i, const char *key, int64_t n) {
    js_item(o, indent, i);
    js_quoted(o, key, (size_t)n);
    js_raw(o, ": ", indent < 0 ? 1 : 2);
}
// The same for a field of a struct, whose name needs no escapes: key is `,"name":`.
void fdg_json_key(js_out *o, int32_t indent, int32_t i, const char *key, int64_t n) {
    if (indent < 0) {
        js_raw(o, key + (i == 0), (size_t)n - (i == 0));
        return;
    }
    js_item(o, indent, i);
    js_raw(o, key + 1, (size_t)n - 1);
    js_raw(o, " ", 1);
}
// After the last item: `]` or `}`.
void fdg_json_close(js_out *o, int32_t indent, int32_t end) {
    js_line(o, indent);
    js_room(o, 1);
    *o->p++ = (char)end;
}

// The whole text; frees o.
const char *fdg_json_take(js_out *o) {
    o->last->len = (size_t)(o->p - o->last->d);
    int64_t n = o->full + (int64_t)o->last->len;
    if (n > INT32_MAX - 64) tn_panic(10, 0, 0, 0);
    char *text = tn_module_room(n), *to = text;
    for (js_block *b = o->first, *next; b; b = next) {
        next = b->next;
        memcpy(to, b->d, b->len);
        to += b->len;
        js_free(b);
    }
    free(o);
    tn_module_room_end(text, n);
    return text;
}

// ---------- reading ----------
// Quick ways for texts that are right. They say -1 for everything else, and json.fdg then goes the long way, which
// also makes the errors.

// The first byte of s from i on that ends or breaks a string: a quote, a backslash or one below 32; n if none does.
int64_t fdg_json_plain(const char *s, int64_t n, int64_t i) {
    for (; i + 8 <= n; i += 8) if (js_special(js_load(s + i))) break;
    for (; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c < 32 || c == '"' || c == '\\') break;
    }
    return i;
}
// Whether the size bytes of s (of n) at at are the text k.
_Bool fdg_json_same(const char *s, int64_t n, int64_t at, int64_t size, const char *k, int64_t k_n) {
    (void)n;
    return size == k_n && !memcmp(s + at, k, (size_t)size);
}
// The place of a key of size bytes at at in the 64 places of std/json.fdg's Reader.keys: a hash of its bytes.
int64_t fdg_json_slot(const char *s, int64_t n, int64_t at, int64_t size) {
    (void)n;
    uint32_t h = 2166136261u;
    for (int64_t i = 0; i < size; i++) h = (h ^ (unsigned char)s[at + i]) * 16777619u;
    return (h ^ h >> 16) & 63;
}
// The closing quote of the string whose text is at i; -1 if there is none.
int64_t fdg_json_closing(const char *s, int64_t n, int64_t i) {
    while ((i = fdg_json_plain(s, n, i)) < n) {
        if (s[i] == '"') return i;
        if (s[i] != '\\') return -1;
        i += 2;
    }
    return -1;
}
static int js_hex4(const char *p, const char *end) {
    int v = 0;
    if (end - p < 4) return -1;
    for (int k = 0; k < 4; k++) {
        int c = (unsigned char)p[k], d = c >= '0' && c <= '9' ? c - '0' : (c | 32) >= 'a' && (c | 32) <= 'f' ? (c | 32) - 'a' + 10 : -1;
        if (d < 0) return -1;
        v = v * 16 + d;
    }
    return v;
}
// The length of the text without its escapes, which goes to `to`; -1 for a bad escape.
static int64_t js_unescape(const char *s, int64_t i, int64_t end, uint8_t *to) {
    uint8_t *o = to;
    while (i < end) {
        int64_t e = fdg_json_plain(s, end, i);
        memcpy(o, s + i, (size_t)(e - i));
        o += e - i;
        if (e == end) break;
        if (s[e] != '\\' || e + 1 >= end) return -1;
        i = e + 2;
        switch (s[e + 1]) {
        case 'n': *o++ = '\n'; break;
        case 't': *o++ = '\t'; break;
        case 'r': *o++ = '\r'; break;
        case 'b': *o++ = 8; break;
        case 'f': *o++ = 12; break;
        case '"': case '\\': case '/': *o++ = (uint8_t)s[e + 1]; break;
        case 'u': {
            int u = js_hex4(s + i, s + end);
            if (u < 0) return -1;
            i += 4;
            if (u >= 0xD800 && u < 0xDC00 && i + 6 <= end && s[i] == '\\' && s[i + 1] == 'u') {
                int low = js_hex4(s + i + 2, s + end);
                if (low >= 0xDC00 && low < 0xE000) {
                    u = 0x10000 + ((u - 0xD800) << 10) + (low - 0xDC00);
                    i += 6;
                }
            }
            if (u < 0x80) *o++ = (uint8_t)u;
            else if (u < 0x800) { *o++ = (uint8_t)(0xC0 | u >> 6); *o++ = (uint8_t)(0x80 | (u & 63)); }
            else if (u < 0x10000) { *o++ = (uint8_t)(0xE0 | u >> 12); *o++ = (uint8_t)(0x80 | (u >> 6 & 63)); *o++ = (uint8_t)(0x80 | (u & 63)); }
            else { *o++ = (uint8_t)(0xF0 | u >> 18); *o++ = (uint8_t)(0x80 | (u >> 12 & 63)); *o++ = (uint8_t)(0x80 | (u >> 6 & 63)); *o++ = (uint8_t)(0x80 | (u & 63)); }
            break;
        }
        default: return -1;
        }
    }
    return o - to;
}
// The text of s from i up to the closing quote at `end`, without its escapes, as a Fledge text; it is never
// longer than with them. ok[0] = 1 if all escapes are right, else 0.
const char *fdg_json_unescape(const char *s, int64_t n, int64_t i, int64_t end, int64_t *ok, int64_t room) {
    if (room < 1) return "";
    ok[0] = 0;
    if (i < 0 || end > n || i > end) return "";
    char *to = tn_module_room(end - i);
    int64_t k = js_unescape(s, i, end, (uint8_t *)to);
    ok[0] = k >= 0;
    tn_module_room_end(to, k < 0 ? 0 : k);
    return to;
}

static inline int js_digit(char c) { return c >= '0' && c <= '9'; }
// w * 10^e as the nearest double (ties to even), for w > 0 and -27 <= e <= 27: exact in 128 bits, rounded once.
static double js_scale(uint64_t w, int e) {
    uint64_t five = 1;
    for (int k = e < 0 ? -e : e; k > 0; k--) five *= 5; // 5^27 < 2^63
    unsigned __int128 x;
    int two = e; // the value is x * 2^two, and a little more if rest
    int rest = 0;
    if (e < 0) {
        int up = __builtin_clzll(w);
        unsigned __int128 a = (unsigned __int128)(w << up) << 64;
        x = a / five;
        rest = x * five != a;
        two -= up + 64;
    } else x = (unsigned __int128)w * five;
    uint64_t high = (uint64_t)(x >> 64);
    int bits = high ? 128 - __builtin_clzll(high) : 64 - __builtin_clzll((uint64_t)x), drop = bits - 53;
    uint64_t m;
    if (drop > 0) { // below 2^-960 or above 2^190 is out of reach here: no subnormals, no infinity
        unsigned __int128 one = 1, low = x & ((one << drop) - 1), half = one << (drop - 1);
        m = (uint64_t)(x >> drop);
        if (low > half || (low == half && (rest || (m & 1)))) m++;
        two += drop;
    } else m = (uint64_t)x;
    uint64_t b = (uint64_t)(two + 1023) << 52;
    double p;
    memcpy(&p, &b, 8);
    return (double)m * p;
}
// Read exact decimal fractions without a wide integer division. For k=1..64,
// inv[k-1] = floor(2^(64 + floor(log2(10^k))) / 10^k), a 64-bit lower bound.
// The product is short of the true numerator by less than w. Fall back if the
// interval straddles a rounding midpoint. A tie is impossible for a strict bound.
static int js_fraction(uint64_t w, int k, double *out) {
    static const uint64_t inv[] = {
        0xccccccccccccccccULL, 0xa3d70a3d70a3d70aULL, 0x83126e978d4fdf3bULL, 0xd1b71758e219652bULL,
        0xa7c5ac471b478423ULL, 0x8637bd05af6c69b5ULL, 0xd6bf94d5e57a42bcULL, 0xabcc77118461cefcULL,
        0x89705f4136b4a597ULL, 0xdbe6fecebdedd5beULL, 0xafebff0bcb24aafeULL, 0x8cbccc096f5088cbULL,
        0xe12e13424bb40e13ULL, 0xb424dc35095cd80fULL, 0x901d7cf73ab0acd9ULL, 0xe69594bec44de15bULL,
        0xb877aa3236a4b449ULL, 0x9392ee8e921d5d07ULL, 0xec1e4a7db69561a5ULL, 0xbce5086492111aeaULL,
        0x971da05074da7beeULL, 0xf1c90080baf72cb1ULL, 0xc16d9a0095928a27ULL, 0x9abe14cd44753b52ULL,
        0xf79687aed3eec551ULL, 0xc612062576589ddaULL, 0x9e74d1b791e07e48ULL, 0xfd87b5f28300ca0dULL,
        0xcad2f7f5359a3b3eULL, 0xa2425ff75e14fc31ULL, 0x81ceb32c4b43fcf4ULL, 0xcfb11ead453994baULL,
        0xa6274bbdd0fadd61ULL, 0x84ec3c97da624ab4ULL, 0xd4ad2dbfc3d07787ULL, 0xaa242499697392d2ULL,
        0x881cea14545c7575ULL, 0xd9c7dced53c72255ULL, 0xae397d8aa96c1b77ULL, 0x8b61313bbabce2c6ULL,
        0xdf01e85f912e37a3ULL, 0xb267ed1940f1c61cULL, 0x8eb98a7a9a5b04e3ULL, 0xe45c10c42a2b3b05ULL,
        0xb6b00d69bb55c8d1ULL, 0x9226712162ab070dULL, 0xe9d71b689dde71afULL, 0xbb127c53b17ec159ULL,
        0x95a8637627989aadULL, 0xef73d256a5c0f77cULL, 0xbf8fdb78849a5f96ULL, 0x993fe2c6d07b7fabULL,
        0xf53304714d9265dfULL, 0xc428d05aa4751e4cULL, 0x9ced737bb6c4183dULL, 0xfb158592be068d2eULL,
        0xc8de047564d20a8bULL, 0xa0b19d2ab70e6ed6ULL, 0x808e17555f3ebf11ULL, 0xcdb02555653131b6ULL,
        0xa48ceaaab75a8e2bULL, 0x83a3eeeef9153e89ULL, 0xd29fe4b18e88640eULL, 0xa87fea27a539e9a5ULL,
    };
    int shift = 64 + ((k * 217706) >> 16); // floor(k*log2(10)), exact for 1..64
    unsigned __int128 z = (unsigned __int128)w * inv[k - 1];
    int drop = 75 - __builtin_clzll((uint64_t)(z >> 64) | 1);
    if (!(z >> 64)) drop = 11;
    unsigned __int128 half = (unsigned __int128)1 << (drop - 1);
    unsigned __int128 rem = z & (2 * half - 1);
    if (rem < half && rem + w > half) return 0;
    uint64_t mantissa = (uint64_t)(z >> drop) + (rem >= half);
    uint64_t bits = ((uint64_t)(1022 + 52 + drop - shift) << 52) + mantissa;
    memcpy(out, &bits, sizeof bits);
    return 1;
}
// The number at i into *out; returns the place after it. -1 for what is not a number in JSON, and for numbers with
// more than 19 digits or a large exponent.
int64_t fdg_json_number(const char *s, int64_t n, int64_t i, double *out, int64_t room) {
    static const double tens[] = { 1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22 };
    if (room < 1 || i < 0 || i >= n) return -1;
    int neg = s[i] == '-';
    i += neg;
    int64_t d = i, dot = 0;
    uint64_t w = 0;
    for (; i < n && js_digit(s[i]); i++) w = w * 10 + (uint64_t)(s[i] - '0');
    int64_t digits = i - d;
    if (digits == 0 || (s[d] == '0' && digits > 1)) return -1;
    if (i < n && s[i] == '.') {
        int64_t f = ++i;
        for (; i < n && js_digit(s[i]); i++) w = w * 10 + (uint64_t)(s[i] - '0');
        dot = i - f;
        if (dot == 0) return -1;
        digits += dot;
    }
    if (digits > 19 && s[d] == '0') {
        digits--;
        for (int64_t j = d+2; j < i && s[j] == '0'; j++) digits--;
    }
    if (digits > 19 || dot > 10000) return -1; // w may have wrapped
    int e = 0;
    if (i < n && (s[i] | 32) == 'e') {
        i++;
        int down = i < n && s[i] == '-';
        if (i < n && (s[i] == '-' || s[i] == '+')) i++;
        int64_t f = i;
        for (; i < n && js_digit(s[i]) && i - f < 4; i++) e = e * 10 + (s[i] - '0');
        if (i == f || (i < n && js_digit(s[i]))) return -1;
        if (down) e = -e;
    }
    e -= (int)dot;
    double v;
    if (w == 0) v = 0;
    else if (w <= (uint64_t)1 << 53 && e >= -22 && e <= 22) v = e < 0 ? (double)w / tens[-e] : (double)w * tens[e];
    else if (e < 0 && e >= -64 && js_fraction(w, -e, &v)) {}
    else if (e >= -27 && e <= 27) v = js_scale(w, e);
    else return -1;
    *out = neg ? -v : v;
    return i;
}
// The same for a whole number of at most 18 digits; -1 also when a fraction or an exponent follows.
int64_t fdg_json_whole(const char *s, int64_t n, int64_t i, int64_t *out, int64_t room) {
    if (room < 1 || i < 0 || i >= n) return -1;
    int neg = s[i] == '-';
    i += neg;
    int64_t d = i, w = 0;
    for (; i < n && js_digit(s[i]) && i - d < 19; i++) w = i - d < 18 ? w * 10 + (s[i] - '0') : w;
    if (i == d || i - d > 18 || (s[d] == '0' && i - d > 1) || (i < n && (s[i] == '.' || (s[i] | 32) == 'e'))) return -1;
    *out = neg ? -w : w;
    return i;
}

// Speculative path for arrays of records with numeric fields. Consume only
// complete rows. The generated reader retries everything else at the original
// byte, including escapes, long numbers, missing keys and malformed input.
static inline int64_t js_ws(const char *s, int64_t n, int64_t i) {
    while (i < n && (s[i] == ' ' || s[i] == '\n' || s[i] == '\r' || s[i] == '\t')) i++;
    return i;
}
static inline int64_t js_ascii_end(const char *s, int64_t n, int64_t i) {
    for (; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c == '"') return i;
        if (c < 32 || c >= 128 || c == '\\') break;
    }
    return -1;
}
static int64_t js_discard(const char *s, int64_t n, int64_t i, int depth) {
    if (i >= n || depth <= 0) return -1;
    char c = s[i];
    if (c == '"') {
        int64_t end = js_ascii_end(s, n, i+1);
        return end < 0 ? -1 : end+1;
    }
    if (c == 'n' || c == 't' || c == 'f') {
        int len = c == 'f' ? 5 : 4;
        const char *word = c == 'f' ? "false" : c == 't' ? "true" : "null";
        return n - i >= len && !memcmp(s+i, word, len) ? i+len : -1;
    }
    if (c != '[' && c != '{') {
        double v;
        return fdg_json_number(s, n, i, &v, 1);
    }
    char close = c == '[' ? ']' : '}';
    i = js_ws(s, n, i+1);
    if (i < n && s[i] == close) return i+1;
    for (;;) {
        if (c == '{') {
            if (i >= n || s[i] != '"' || (i = js_ascii_end(s, n, i+1)) < 0) return -1;
            i = js_ws(s, n, i+1);
            if (i >= n || s[i] != ':') return -1;
            i = js_ws(s, n, i+1);
        }
        i = js_discard(s, n, i, depth-1);
        if (i < 0 || (i = js_ws(s, n, i)) >= n) return -1;
        if (s[i] == close) return i+1;
        if (s[i] != ',') return -1;
        i = js_ws(s, n, i+1);
    }
}
// Schema is a comma-separated list of field names. A negative depth means
// the previous item has already been consumed and a comma is required.
int64_t fdg_json_rows(const char *s, int64_t n, int64_t i, const char *schema, int64_t len, double *out, int64_t room, int64_t depth) {
    if (i < 0 || i >= n || n > INT32_MAX || room <= 0 || room > INT32_MAX || depth < -498 || depth > 498) return 0;
    int64_t start[32], size[32];
    int fields = 0;
    for (int64_t j = 0; j < len;) {
        if (fields == 32) return 0;
        start[fields] = j;
        while (j < len && schema[j] != ',') ++j;
        size[fields] = j - start[fields];
        fields++;
        j++;
    }
    if (!fields) return 0;
    uint32_t all = UINT32_MAX >> (32-fields);
    int64_t count = 0, end = 0;
    int limit = 499 - (depth < 0 ? -depth : depth);
    if (limit > 32) limit = 32;
    while (room >= fields) {
        i = js_ws(s, n, i);
        if (count || depth < 0) {
            if (i >= n || s[i] != ',') break;
            i = js_ws(s, n, i+1);
        }
        if (i >= n || s[i++] != '{') break;
        uint32_t seen = 0;
        for (;;) {
            i = js_ws(s, n, i);
            if (i >= n || s[i++] != '"') goto done;
            int64_t key = i;
            i = js_ascii_end(s, n, i);
            if (i < 0) goto done;
            int f = 0;
            while (f < fields && (size[f] != i-key || memcmp(s+key, schema+start[f], i-key))) ++f;
            i = js_ws(s, n, i+1);
            if (i >= n || s[i++] != ':') goto done;
            i = js_ws(s, n, i);
            if (f < fields) {
                i = fdg_json_number(s, n, i, out+f, 1);
                seen |= 1U << f;
            } else i = js_discard(s, n, i, limit);
            if (i < 0 || (i = js_ws(s, n, i)) >= n) goto done;
            if (s[i] == '}') break;
            if (s[i++] != ',') goto done;
        }
        if (seen != all) break;
        end = ++i;
        count++;
        out += fields;
        room -= fields;
    }
done:
    return (count << 32) | end;
}
