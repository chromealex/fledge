// Regular expressions in linear time, for the Fledge module `regex`.
//
// The same design as RE2 and Rust's regex crate, written small: a pattern is parsed into a tree and compiled
// into a Thompson NFA (byte-level, UTF-8 aware). There is no backtracking, so every search takes time linear
// in the text (times the size of the pattern). A search runs in up to three passes:
//   1. a lazy DFA runs forward and finds where the leftmost-first match ends,
//   2. a lazy DFA of the reversed pattern runs back from there and finds where it starts,
//   3. only when the pattern has groups, a bounded backtracker (or, for long matches, a Pike VM) runs over
//      just that match to find them.
// The DFAs build their states while they run and keep them in a cache of bounded size. If the cache fills up
// too fast, the search falls back to the Pike VM, which is slower but still linear.
// Literal prefixes are found with memchr and a vector memmem; a pattern that is only a literal does not run the DFA at all.
// A pattern with a literal inside (\w+@example\.com) is searched from that literal: see rx_search_inner.
//
// Syntax (RE2's, without Unicode classes): . [abc] [^a-z] [[:alpha:]] \d \w \s \D \W \S \b \B ^ $ \A \z
// * + ? {n} {n,} {n,m} and lazy *? +? ?? {n,m}?, (x) (?:x) (?P<name>x) (?<name>x), flags (?i) (?m) (?s) (?i:x),
// escapes \n \t \r \f \v \a \xHH \x{HHHH} \\ \. and so on. \d \w \s and (?i) are ASCII-only, as in RE2.
// `.` and classes match whole UTF-8 characters, never parts of one.
//
// Every compiled pattern is kept in a small cache per thread, so programs can pass the pattern text each time.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
// memmem with the vector code of the runtime (src/runtime.c, "simd"): pasted after it in release builds,
// linked to it otherwise.
#ifdef TN_SIMD_H
#define rx_memmem(h, hn, n, nn) (const uint8_t *)tn_memmem_fast((const char *)(h), hn, (const char *)(n), nn)
#define rx_sets3 tn_sets3_fast
#define rx_sets3_tables tn_sets3_tables
#define rx_sets3_vector tn_sets3_vector
#else
const char *tn_memmem_simd(const char *h, size_t hn, const char *n, size_t nn);
size_t tn_sets3_simd(const uint8_t *p, size_t n, const uint8_t sets[3][256], const uint8_t tab[6][16]);
void tn_sets3_tables_simd(const uint8_t sets[3][256], uint8_t tab[6][16]);
int tn_sets3_vector_simd(void);
#define rx_memmem(h, hn, n, nn) (const uint8_t *)tn_memmem_simd((const char *)(h), hn, (const char *)(n), nn)
#define rx_sets3 tn_sets3_simd
#define rx_sets3_tables tn_sets3_tables_simd
#define rx_sets3_vector tn_sets3_vector_simd
#endif


enum { RX_OP_BYTE, RX_OP_SET, RX_OP_SPLIT, RX_OP_JMP, RX_OP_SAVE, RX_OP_ASSERT, RX_OP_MATCH };
enum { RX_A_BOT, RX_A_EOT, RX_A_BOL, RX_A_EOL, RX_A_WORD, RX_A_NWORD };
typedef struct { uint8_t op, lo, hi; int x, y; } rx_inst;
typedef struct {
    rx_inst *in; int n, cap;
    uint8_t (*sets)[32]; int nsets, setcap;
    int start;      // anchored start
    int ustart;     // unanchored start: a lazy .*? loop in front of start (forward program only)
    int asserts;    // whether there is any RX_OP_ASSERT
} rx_prog;

// ---------- syntax tree ----------
enum { RX_N_EMPTY, RX_N_CLASS, RX_N_CAT, RX_N_ALT, RX_N_REP, RX_N_GROUP, RX_N_ASSERT };
typedef struct { uint32_t lo, hi; } rx_range;
typedef struct rx_node {
    int kind;
    int min, max, greedy;      // RX_N_REP; max -1 is no limit
    int group;                 // RX_N_GROUP: number of the group; RX_N_ASSERT: kind
    rx_range *r; int nr;       // RX_N_CLASS: sorted, merged code point ranges
    struct rx_node **kids; int nk;
} rx_node;

typedef struct {
    const unsigned char *p, *end, *begin;
    int flags;                 // RX_F_I, RX_F_M, RX_F_S
    int ngroups;
    char **names; int namecap;
    const char *err;
    rx_node **all; int nall, allcap; // every node, to free them
} rx_parser;
enum { RX_F_I = 1, RX_F_M = 2, RX_F_S = 4 };

static rx_node *rx_new(rx_parser *ps, int kind) {
    rx_node *n = calloc(1, sizeof *n);
    if (!n) { ps->err = "out of memory"; return 0; }
    n->kind = kind;
    if (ps->nall == ps->allcap) {
        ps->allcap = ps->allcap ? ps->allcap * 2 : 64;
        ps->all = realloc(ps->all, sizeof *ps->all * (size_t)ps->allcap);
    }
    ps->all[ps->nall++] = n;
    return n;
}
static void rx_kid(rx_node *n, rx_node *k) {
    if ((n->nk & (n->nk - 1)) == 0) n->kids = realloc(n->kids, sizeof *n->kids * (size_t)(n->nk ? n->nk * 2 : 1));
    n->kids[n->nk++] = k;
}
static void rx_add_range(rx_node *n, uint32_t lo, uint32_t hi) {
    if ((n->nr & (n->nr - 1)) == 0) n->r = realloc(n->r, sizeof *n->r * (size_t)(n->nr ? n->nr * 2 : 1));
    n->r[n->nr].lo = lo; n->r[n->nr].hi = hi; n->nr++;
}
static int rx_cmp_range(const void *a, const void *b) {
    const rx_range *x = a, *y = b;
    return x->lo < y->lo ? -1 : x->lo > y->lo;
}
static void rx_norm(rx_node *n) {
    if (!n->nr) return;
    qsort(n->r, (size_t)n->nr, sizeof *n->r, rx_cmp_range);
    int k = 0;
    for (int i = 1; i < n->nr; i++) {
        if (n->r[i].lo <= n->r[k].hi + 1) { if (n->r[i].hi > n->r[k].hi) n->r[k].hi = n->r[i].hi; }
        else n->r[++k] = n->r[i];
    }
    n->nr = k + 1;
}
static void rx_negate(rx_node *n) {
    rx_norm(n);
    rx_range *old = n->r; int nold = n->nr;
    n->r = 0; n->nr = 0;
    uint32_t next = 0;
    for (int i = 0; i < nold; i++) {
        if (old[i].lo > next) rx_add_range(n, next, old[i].lo - 1);
        next = old[i].hi + 1;
    }
    if (next <= 0x10FFFF) rx_add_range(n, next, 0x10FFFF);
    free(old);
}
static void rx_fold(rx_node *n) { // add the other ASCII case of every letter
    int k = n->nr;
    for (int i = 0; i < k; i++) {
        uint32_t lo = n->r[i].lo, hi = n->r[i].hi;
        uint32_t a = lo > 'a' ? lo : 'a', b = hi < 'z' ? hi : 'z';
        if (a <= b) rx_add_range(n, a - 32, b - 32);
        a = lo > 'A' ? lo : 'A'; b = hi < 'Z' ? hi : 'Z';
        if (a <= b) rx_add_range(n, a + 32, b + 32);
    }
    rx_norm(n);
}

static int rx_utf8_decode(rx_parser *ps, uint32_t *cp) {
    const unsigned char *s = ps->p;
    long n = ps->end - s;
    unsigned c = s[0];
    int k = c < 0x80 ? 1 : c >= 0xc2 && c <= 0xdf ? 2 : (c & 0xf0) == 0xe0 ? 3 : c >= 0xf0 && c <= 0xf4 ? 4 : 0;
    if (!k || k > n) { ps->err = "pattern is not valid UTF-8"; return 0; }
    uint32_t v = k == 1 ? c : k == 2 ? c & 0x1f : k == 3 ? c & 0x0f : c & 0x07;
    for (int i = 1; i < k; i++) {
        if ((s[i] & 0xc0) != 0x80) { ps->err = "pattern is not valid UTF-8"; return 0; }
        v = v << 6 | (s[i] & 0x3f);
    }
    if ((k == 3 && v < 0x800) || (k == 4 && (v < 0x10000 || v > 0x10FFFF)) || (v >= 0xD800 && v <= 0xDFFF)) {
        ps->err = "pattern is not valid UTF-8"; return 0;
    }
    ps->p += k;
    *cp = v;
    return 1;
}

static rx_node *rx_parse_alt(rx_parser *ps, int depth);

static int rx_hex(int c) {
    return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
}
// The class of \d \w \s (lower case) added to n, negated for the upper case letter.
static void rx_perl(rx_node *n, int c) {
    rx_node tmp = {0};
    int l = c | 32;
    if (l == 'd') rx_add_range(&tmp, '0', '9');
    else if (l == 'w') { rx_add_range(&tmp, '0', '9'); rx_add_range(&tmp, 'A', 'Z'); rx_add_range(&tmp, 'a', 'z'); rx_add_range(&tmp, '_', '_'); }
    else { rx_add_range(&tmp, '\t', '\r'); rx_add_range(&tmp, ' ', ' '); }
    if (c != l) rx_negate(&tmp);
    for (int i = 0; i < tmp.nr; i++) rx_add_range(n, tmp.r[i].lo, tmp.r[i].hi);
    free(tmp.r);
}
// After a backslash: a single code point in *cp (returns 1), a Perl class added to cls (returns 2),
// an assertion in *cp (returns 3, only outside classes), or 0 with ps->err.
static int rx_escape(rx_parser *ps, uint32_t *cp, rx_node *cls, int in_class) {
    if (ps->p >= ps->end) { ps->err = "pattern ends with a backslash"; return 0; }
    int c = *ps->p++;
    switch (c) {
    case 'n': *cp = '\n'; return 1;
    case 't': *cp = '\t'; return 1;
    case 'r': *cp = '\r'; return 1;
    case 'f': *cp = '\f'; return 1;
    case 'v': *cp = '\v'; return 1;
    case 'a': *cp = 7; return 1;
    case 'd': case 'D': case 'w': case 'W': case 's': case 'S': rx_perl(cls, c); return 2;
    case 'x': {
        uint32_t v = 0;
        if (ps->p < ps->end && *ps->p == '{') {
            ps->p++;
            int digits = 0;
            while (ps->p < ps->end && *ps->p != '}') {
                int h = rx_hex(*ps->p++);
                if (h < 0 || ++digits > 6) { ps->err = "bad \\x{...} escape"; return 0; }
                v = v * 16 + (uint32_t)h;
            }
            if (ps->p >= ps->end || !digits) { ps->err = "bad \\x{...} escape"; return 0; }
            ps->p++;
        } else {
            for (int i = 0; i < 2; i++) {
                int h = ps->p < ps->end ? rx_hex(*ps->p++) : -1;
                if (h < 0) { ps->err = "\\x needs two hex digits"; return 0; }
                v = v * 16 + (uint32_t)h;
            }
        }
        if (v > 0x10FFFF || (v >= 0xD800 && v <= 0xDFFF)) { ps->err = "\\x escape is not a valid code point"; return 0; }
        *cp = v; return 1;
    }
    }
    if (!in_class) {
        switch (c) {
        case 'b': *cp = RX_A_WORD; return 3;
        case 'B': *cp = RX_A_NWORD; return 3;
        case 'A': *cp = RX_A_BOT; return 3;
        case 'z': *cp = RX_A_EOT; return 3;
        }
    }
    if (c < 0x80 && !((c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'))) { *cp = (uint32_t)c; return 1; }
    ps->err = "unknown escape; write \\\\ for a backslash";
    return 0;
}

static const struct { const char *name; const char *ranges; } rx_posix[] = {
    {"alnum", "09AZaz"}, {"alpha", "AZaz"}, {"ascii", "\x01\x7f"}, {"blank", "\t\t  "}, {"cntrl", "\x01\x1f\x7f\x7f"},
    {"digit", "09"}, {"graph", "!~"}, {"lower", "az"}, {"print", " ~"}, {"punct", "!/:@[`{~"},
    {"space", "\t\r  "}, {"upper", "AZ"}, {"word", "09AZaz__"}, {"xdigit", "09AFaf"},
};

static rx_node *rx_parse_class(rx_parser *ps) {
    rx_node *n = rx_new(ps, RX_N_CLASS);
    if (!n) return 0;
    int neg = 0;
    if (ps->p < ps->end && *ps->p == '^') { neg = 1; ps->p++; }
    int first = 1;
    for (;;) {
        if (ps->p >= ps->end) { ps->err = "missing ] at the end of a class"; return 0; }
        if (*ps->p == ']' && !first) { ps->p++; break; }
        first = 0;
        if (*ps->p == '[' && ps->p + 1 < ps->end && ps->p[1] == ':') {
            const unsigned char *close = ps->p + 2;
            while (close + 1 < ps->end && !(close[0] == ':' && close[1] == ']')) close++;
            if (close + 1 < ps->end) {
                int pneg = ps->p[2] == '^';
                const unsigned char *name = ps->p + 2 + pneg;
                size_t len = (size_t)(close - name);
                int found = 0;
                for (size_t i = 0; i < sizeof rx_posix / sizeof *rx_posix; i++) {
                    if (strlen(rx_posix[i].name) == len && !memcmp(rx_posix[i].name, name, len)) {
                        rx_node tmp = {0};
                        for (const char *r = rx_posix[i].ranges; *r; r += 2) rx_add_range(&tmp, (uint8_t)r[0], (uint8_t)r[1]);
                        if (pneg) rx_negate(&tmp);
                        for (int j = 0; j < tmp.nr; j++) rx_add_range(n, tmp.r[j].lo, tmp.r[j].hi);
                        free(tmp.r);
                        found = 1;
                    }
                }
                if (!found) { ps->err = "unknown [:class:] name"; return 0; }
                ps->p = close + 2;
                continue;
            }
        }
        uint32_t lo, hi;
        if (*ps->p == '\\') {
            ps->p++;
            int k = rx_escape(ps, &lo, n, 1);
            if (!k) return 0;
            if (k == 2) continue;
        } else if (!rx_utf8_decode(ps, &lo)) return 0;
        hi = lo;
        if (ps->p + 1 < ps->end && *ps->p == '-' && ps->p[1] != ']') {
            ps->p++;
            if (*ps->p == '\\') {
                ps->p++;
                rx_node dummy = {0};
                int k = rx_escape(ps, &hi, &dummy, 1);
                free(dummy.r);
                if (!k) return 0;
                if (k == 2) { ps->err = "a class like \\d cannot end a range"; return 0; }
            } else if (!rx_utf8_decode(ps, &hi)) return 0;
            if (hi < lo) { ps->err = "range in a class goes backwards"; return 0; }
        }
        rx_add_range(n, lo, hi);
    }
    if (ps->flags & RX_F_I) rx_fold(n);
    if (neg) rx_negate(n); else rx_norm(n);
    return n;
}

static rx_node *rx_lit(rx_parser *ps, uint32_t cp) {
    rx_node *n = rx_new(ps, RX_N_CLASS);
    if (!n) return 0;
    rx_add_range(n, cp, cp);
    if (ps->flags & RX_F_I) rx_fold(n);
    return n;
}

static int rx_number(rx_parser *ps, int *v) {
    if (ps->p >= ps->end || *ps->p < '0' || *ps->p > '9') return 0;
    long x = 0;
    while (ps->p < ps->end && *ps->p >= '0' && *ps->p <= '9') { x = x * 10 + (*ps->p++ - '0'); if (x > 1000) x = 1001; }
    *v = (int)x;
    return 1;
}

static rx_node *rx_parse_atom(rx_parser *ps, int depth) {
    unsigned c = *ps->p;
    if (c == '(') {
        ps->p++;
        int group = -1, saved = ps->flags;
        if (ps->p < ps->end && *ps->p == '?') {
            ps->p++;
            if (ps->p < ps->end && (*ps->p == 'P' || *ps->p == '<')) {
                if (*ps->p == 'P') ps->p++;
                if (ps->p >= ps->end || *ps->p != '<') { ps->err = "write a named group as (?P<name>...)"; return 0; }
                ps->p++;
                const unsigned char *name = ps->p;
                while (ps->p < ps->end && *ps->p != '>') {
                    unsigned d = *ps->p;
                    if (!((d >= '0' && d <= '9' && ps->p > name) || (d >= 'a' && d <= 'z') || (d >= 'A' && d <= 'Z') || d == '_')) {
                        ps->err = "a group name has letters, digits and _"; return 0;
                    }
                    ps->p++;
                }
                if (ps->p >= ps->end || ps->p == name) { ps->err = "missing > after a group name"; return 0; }
                size_t len = (size_t)(ps->p - name);
                ps->p++;
                for (int i = 1; i <= ps->ngroups; i++)
                    if (ps->names[i] && strlen(ps->names[i]) == len && !memcmp(ps->names[i], name, len)) { ps->err = "two groups with the same name"; return 0; }
                group = ++ps->ngroups;
                if (group >= ps->namecap) { ps->namecap = group * 2 + 4; ps->names = realloc(ps->names, sizeof *ps->names * (size_t)ps->namecap); }
                ps->names[group] = malloc(len + 1);
                memcpy(ps->names[group], name, len); ps->names[group][len] = 0;
            } else {
                int on = 1, f = ps->flags;
                for (;;) {
                    if (ps->p >= ps->end) { ps->err = "missing ) after flags"; return 0; }
                    unsigned d = *ps->p++;
                    if (d == 'i') f = on ? f | RX_F_I : f & ~RX_F_I;
                    else if (d == 'm') f = on ? f | RX_F_M : f & ~RX_F_M;
                    else if (d == 's') f = on ? f | RX_F_S : f & ~RX_F_S;
                    else if (d == '-' && on) on = 0;
                    else if (d == ')') { ps->flags = f; return rx_new(ps, RX_N_EMPTY); } // (?i): to the end of the group
                    else if (d == ':') break;
                    else { ps->err = "unknown flag; use i, m or s"; return 0; }
                }
                ps->flags = f;
            }
        } else {
            group = ++ps->ngroups;
            if (group >= ps->namecap) { ps->namecap = group * 2 + 4; ps->names = realloc(ps->names, sizeof *ps->names * (size_t)ps->namecap); }
            ps->names[group] = 0;
        }
        rx_node *in = rx_parse_alt(ps, depth + 1);
        if (!in) return 0;
        if (ps->p >= ps->end || *ps->p != ')') { ps->err = "missing )"; return 0; }
        ps->p++;
        ps->flags = saved;
        if (group < 0) return in;
        rx_node *g = rx_new(ps, RX_N_GROUP);
        if (!g) return 0;
        g->group = group;
        rx_kid(g, in);
        return g;
    }
    if (c == '[') { ps->p++; return rx_parse_class(ps); }
    if (c == '.') {
        ps->p++;
        rx_node *n = rx_new(ps, RX_N_CLASS);
        if (!n) return 0;
        if (ps->flags & RX_F_S) rx_add_range(n, 0, 0x10FFFF);
        else { rx_add_range(n, 0, '\n' - 1); rx_add_range(n, '\n' + 1, 0x10FFFF); }
        return n;
    }
    if (c == '^' || c == '$') {
        ps->p++;
        rx_node *n = rx_new(ps, RX_N_ASSERT);
        if (!n) return 0;
        n->group = c == '^' ? (ps->flags & RX_F_M ? RX_A_BOL : RX_A_BOT) : (ps->flags & RX_F_M ? RX_A_EOL : RX_A_EOT);
        return n;
    }
    if (c == '\\') {
        ps->p++;
        rx_node *n = rx_new(ps, RX_N_CLASS);
        if (!n) return 0;
        uint32_t cp;
        int k = rx_escape(ps, &cp, n, 0);
        if (!k) return 0;
        if (k == 1) { rx_add_range(n, cp, cp); if (ps->flags & RX_F_I) rx_fold(n); }
        if (k == 2) rx_norm(n);
        if (k == 3) { n->kind = RX_N_ASSERT; n->group = (int)cp; }
        return n;
    }
    if (c == '*' || c == '+' || c == '?') { ps->err = "nothing to repeat before *, + or ?"; return 0; }
    if (c == ')') { ps->err = "unmatched )"; return 0; }
    uint32_t cp;
    if (!rx_utf8_decode(ps, &cp)) return 0;
    return rx_lit(ps, cp);
}

static rx_node *rx_parse_cat(rx_parser *ps, int depth) {
    rx_node *cat = rx_new(ps, RX_N_CAT);
    if (!cat) return 0;
    while (ps->p < ps->end && *ps->p != '|' && *ps->p != ')') {
        rx_node *a = rx_parse_atom(ps, depth);
        if (!a) return 0;
        for (;;) {
            if (ps->p >= ps->end) break;
            int min, max;
            unsigned q = *ps->p;
            const unsigned char *at = ps->p;
            if (q == '*') { min = 0; max = -1; ps->p++; }
            else if (q == '+') { min = 1; max = -1; ps->p++; }
            else if (q == '?') { min = 0; max = 1; ps->p++; }
            else if (q == '{') {
                ps->p++;
                if (!rx_number(ps, &min)) { ps->p = at; break; } // a { that is not a count is a literal, as in RE2
                max = min;
                if (ps->p < ps->end && *ps->p == ',') {
                    ps->p++;
                    max = -1;
                    if (ps->p < ps->end && *ps->p != '}' && !rx_number(ps, &max)) { ps->p = at; break; }
                }
                if (ps->p >= ps->end || *ps->p != '}') { ps->p = at; break; }
                ps->p++;
                if (min > 1000 || max > 1000) { ps->err = "count in {n,m} is above 1000"; return 0; }
                if (max >= 0 && max < min) { ps->err = "{n,m} with m below n"; return 0; }
            } else break;
            if (a->kind == RX_N_ASSERT || a->kind == RX_N_EMPTY) { ps->err = "nothing to repeat before a count"; return 0; }
            rx_node *r = rx_new(ps, RX_N_REP);
            if (!r) return 0;
            r->min = min; r->max = max; r->greedy = 1;
            if (ps->p < ps->end && *ps->p == '?') { r->greedy = 0; ps->p++; }
            rx_kid(r, a);
            a = r;
        }
        rx_kid(cat, a);
    }
    return cat;
}
static rx_node *rx_parse_alt(rx_parser *ps, int depth) {
    if (depth > 200) { ps->err = "groups are nested too deep"; return 0; }
    rx_node *alt = rx_new(ps, RX_N_ALT);
    if (!alt) return 0;
    for (;;) {
        rx_node *c = rx_parse_cat(ps, depth);
        if (!c) return 0;
        rx_kid(alt, c);
        if (ps->p < ps->end && *ps->p == '|') { ps->p++; continue; }
        break;
    }
    return alt->nk == 1 ? alt->kids[0] : alt;
}

// ---------- compiler ----------
typedef struct { int start; unsigned holes; } rx_frag; // holes: list through the unpatched fields, see rx_patch
typedef struct { rx_prog *pg; int reverse; const char *err; } rx_comp;
#define RX_MAX_INST 100000

static int rx_emit(rx_comp *c, int op, int lo, int hi, int x, int y) {
    rx_prog *pg = c->pg;
    if (pg->n >= RX_MAX_INST) { c->err = "pattern is too large"; return -1; }
    if (pg->n == pg->cap) {
        pg->cap = pg->cap ? pg->cap * 2 : 64;
        pg->in = realloc(pg->in, sizeof *pg->in * (size_t)pg->cap);
    }
    rx_inst *i = &pg->in[pg->n];
    i->op = (uint8_t)op; i->lo = (uint8_t)lo; i->hi = (uint8_t)hi; i->x = x; i->y = y;
    return pg->n++;
}
// A hole is pc*2 (field x) or pc*2+1 (field y), plus one so that 0 ends the list.
static unsigned rx_hole(int pc, int field) { return (unsigned)(pc * 2 + field) + 1; }
static int *rx_field(rx_prog *pg, unsigned h) { h--; return h & 1 ? &pg->in[h >> 1].y : &pg->in[h >> 1].x; }
static void rx_patch(rx_prog *pg, unsigned h, int to) {
    while (h) { int *f = rx_field(pg, h); unsigned next = (unsigned)*f; *f = to; h = next; }
}
static unsigned rx_append(rx_prog *pg, unsigned a, unsigned b) {
    if (!a) return b;
    unsigned h = a;
    for (;;) { int *f = rx_field(pg, h); if (!*f) { *f = (int)b; return a; } h = (unsigned)*f; }
}

static rx_frag rx_none = {-1, 0};

// A sequence of byte ranges, as one UTF-8 character of a class.
static rx_frag rx_seq(rx_comp *c, const uint8_t *lo, const uint8_t *hi, int n) {
    rx_frag f = rx_none;
    unsigned holes = 0;
    for (int k = 0; k < n; k++) {
        int i = c->reverse ? n - 1 - k : k;
        int pc = rx_emit(c, RX_OP_BYTE, lo[i], hi[i], 0, 0);
        if (pc < 0) return rx_none;
        if (f.start < 0) f.start = pc; else rx_patch(c->pg, holes, pc);
        holes = rx_hole(pc, 0);
    }
    f.holes = holes;
    return f;
}
static rx_frag rx_alt2(rx_comp *c, rx_frag a, rx_frag b) {
    if (a.start < 0) return b;
    if (b.start < 0) return a;
    int pc = rx_emit(c, RX_OP_SPLIT, 0, 0, a.start, b.start);
    if (pc < 0) return rx_none;
    rx_frag f = {pc, rx_append(c->pg, a.holes, b.holes)};
    return f;
}
static int rx_enc(uint32_t v, uint8_t *b) {
    if (v < 0x80) { b[0] = (uint8_t)v; return 1; }
    if (v < 0x800) { b[0] = (uint8_t)(0xC0 | v >> 6); b[1] = (uint8_t)(0x80 | (v & 63)); return 2; }
    if (v < 0x10000) { b[0] = (uint8_t)(0xE0 | v >> 12); b[1] = (uint8_t)(0x80 | (v >> 6 & 63)); b[2] = (uint8_t)(0x80 | (v & 63)); return 3; }
    b[0] = (uint8_t)(0xF0 | v >> 18); b[1] = (uint8_t)(0x80 | (v >> 12 & 63)); b[2] = (uint8_t)(0x80 | (v >> 6 & 63)); b[3] = (uint8_t)(0x80 | (v & 63));
    return 4;
}
// Splits [lo, hi] (both above 0x7F) into ranges whose UTF-8 forms differ only by a range in each byte.
static rx_frag rx_utf8(rx_comp *c, uint32_t lo, uint32_t hi, rx_frag acc) {
    if (c->err || lo > hi) return acc;
    if (lo <= 0xDFFF && hi >= 0xD800) {
        if (lo < 0xD800) acc = rx_utf8(c, lo, 0xD7FF, acc);
        if (hi > 0xDFFF) acc = rx_utf8(c, 0xE000, hi, acc);
        return acc;
    }
    static const uint32_t bound[] = {0x7F, 0x7FF, 0xFFFF};
    for (int i = 0; i < 3; i++)
        if (lo <= bound[i] && hi > bound[i]) return rx_utf8(c, bound[i] + 1, hi, rx_utf8(c, lo, bound[i], acc));
    uint8_t a[4], b[4];
    int n = rx_enc(lo, a);
    for (int i = 1; i < n; i++) {
        uint32_t m = (1u << (6 * i)) - 1;
        if ((lo & ~m) != (hi & ~m)) {
            if (lo & m) return rx_utf8(c, (lo | m) + 1, hi, rx_utf8(c, lo, lo | m, acc));
            if ((hi & m) != m) return rx_utf8(c, hi & ~m, hi, rx_utf8(c, lo, (hi & ~m) - 1, acc));
        }
    }
    rx_enc(hi, b);
    return rx_alt2(c, acc, rx_seq(c, a, b, n));
}
static rx_frag rx_class(rx_comp *c, rx_node *n) {
    rx_frag f = rx_none;
    // ASCII part: one instruction
    uint8_t set[32] = {0};
    int count = 0, lo = -1, hi = -1;
    for (int i = 0; i < n->nr && n->r[i].lo < 0x80; i++) {
        uint32_t h = n->r[i].hi < 0x7F ? n->r[i].hi : 0x7F;
        for (uint32_t b = n->r[i].lo; b <= h; b++) set[b >> 3] |= (uint8_t)(1 << (b & 7));
        if (lo < 0) lo = (int)n->r[i].lo;
        hi = (int)h;
        count++;
    }
    if (count == 1) {
        int pc = rx_emit(c, RX_OP_BYTE, lo, hi, 0, 0);
        if (pc < 0) return rx_none;
        f.start = pc; f.holes = rx_hole(pc, 0);
    } else if (count > 1) {
        rx_prog *pg = c->pg;
        if (pg->nsets == pg->setcap) { pg->setcap = pg->setcap ? pg->setcap * 2 : 8; pg->sets = realloc(pg->sets, 32 * (size_t)pg->setcap); }
        memcpy(pg->sets[pg->nsets], set, 32);
        int pc = rx_emit(c, RX_OP_SET, 0, 0, 0, pg->nsets++);
        if (pc < 0) return rx_none;
        f.start = pc; f.holes = rx_hole(pc, 0);
    }
    for (int i = 0; i < n->nr; i++) {
        if (n->r[i].hi < 0x80) continue;
        f = rx_utf8(c, n->r[i].lo < 0x80 ? 0x80 : n->r[i].lo, n->r[i].hi, f);
    }
    if (f.start < 0 && !c->err) { // an empty class never matches: a byte range that no byte is in
        int pc = rx_emit(c, RX_OP_SET, 0, 0, 0, -1);
        if (pc < 0) return rx_none;
        f.start = pc; f.holes = rx_hole(pc, 0);
    }
    return f;
}
static rx_frag rx_empty(rx_comp *c) {
    int pc = rx_emit(c, RX_OP_JMP, 0, 0, 0, 0);
    rx_frag f = {pc, pc < 0 ? 0 : rx_hole(pc, 0)};
    return f;
}
static rx_frag rx_cat2(rx_comp *c, rx_frag a, rx_frag b) {
    (void)c;
    rx_patch(c->pg, a.holes, b.start);
    rx_frag f = {a.start, b.holes};
    return f;
}

static rx_frag rx_compile(rx_comp *c, rx_node *n) {
    if (c->err) return rx_none;
    switch (n->kind) {
    case RX_N_EMPTY: return rx_empty(c);
    case RX_N_CLASS: return rx_class(c, n);
    case RX_N_ASSERT: {
        int k = n->group;
        if (c->reverse) k = k == RX_A_BOT ? RX_A_EOT : k == RX_A_EOT ? RX_A_BOT : k == RX_A_BOL ? RX_A_EOL : k == RX_A_EOL ? RX_A_BOL : k;
        int pc = rx_emit(c, RX_OP_ASSERT, 0, 0, 0, k);
        c->pg->asserts = 1;
        rx_frag f = {pc, pc < 0 ? 0 : rx_hole(pc, 0)};
        return f;
    }
    case RX_N_CAT: {
        if (!n->nk) return rx_empty(c);
        rx_frag f = rx_none;
        for (int k = 0; k < n->nk; k++) {
            rx_frag g = rx_compile(c, n->kids[c->reverse ? n->nk - 1 - k : k]);
            if (c->err) return rx_none;
            f = f.start < 0 ? g : rx_cat2(c, f, g);
        }
        return f;
    }
    case RX_N_ALT: {
        // a | b | c  ->  split(a, split(b, c)), so that the first alternative has priority
        rx_frag f = rx_compile(c, n->kids[n->nk - 1]);
        for (int k = n->nk - 2; k >= 0 && !c->err; k--) {
            rx_frag g = rx_compile(c, n->kids[k]);
            if (c->err) return rx_none;
            int pc = rx_emit(c, RX_OP_SPLIT, 0, 0, g.start, f.start);
            if (pc < 0) return rx_none;
            f.start = pc; f.holes = rx_append(c->pg, g.holes, f.holes);
        }
        return f;
    }
    case RX_N_GROUP: {
        if (c->reverse) return rx_compile(c, n->kids[0]); // the reversed program only finds where a match starts
        int a = rx_emit(c, RX_OP_SAVE, 0, 0, 0, 2 * n->group);
        if (a < 0) return rx_none;
        rx_frag in = rx_compile(c, n->kids[0]);
        if (c->err) return rx_none;
        c->pg->in[a].x = in.start;
        int b = rx_emit(c, RX_OP_SAVE, 0, 0, 0, 2 * n->group + 1);
        if (b < 0) return rx_none;
        rx_patch(c->pg, in.holes, b);
        rx_frag f = {a, rx_hole(b, 0)};
        return f;
    }
    case RX_N_REP: {
        rx_node *k = n->kids[0];
        rx_frag f = rx_none;
        // the required copies
        int req = n->max < 0 && n->min > 0 ? n->min - 1 : n->min;
        for (int i = 0; i < req; i++) {
            rx_frag g = rx_compile(c, k);
            if (c->err) return rx_none;
            f = f.start < 0 ? g : rx_cat2(c, f, g);
        }
        if (n->max < 0) {
            // x* or, after n-1 copies, x+
            rx_frag g = rx_compile(c, k);
            if (c->err) return rx_none;
            int pc = rx_emit(c, RX_OP_SPLIT, 0, 0, 0, 0);
            if (pc < 0) return rx_none;
            rx_patch(c->pg, g.holes, pc);
            rx_frag loop;
            if (n->greedy) { c->pg->in[pc].x = g.start; loop.holes = rx_hole(pc, 1); }
            else { c->pg->in[pc].y = g.start; loop.holes = rx_hole(pc, 0); }
            loop.start = g.start;
            if (n->min == 0) {
                // x* is compiled as (x+)?, as in Rust: an x that matches empty text still counts once for its groups
                int opt = rx_emit(c, RX_OP_SPLIT, 0, 0, 0, 0);
                if (opt < 0) return rx_none;
                if (n->greedy) { c->pg->in[opt].x = g.start; loop.holes = rx_append(c->pg, loop.holes, rx_hole(opt, 1)); }
                else { c->pg->in[opt].y = g.start; loop.holes = rx_append(c->pg, loop.holes, rx_hole(opt, 0)); }
                loop.start = opt;
            }
            f = f.start < 0 ? loop : rx_cat2(c, f, loop);
            return f;
        }
        // optional copies, nested: (x(x(x)?)?)?
        int opt = n->max - n->min;
        rx_frag tail = rx_none;
        unsigned outs = 0;
        int first = -1;
        for (int i = 0; i < opt; i++) {
            rx_frag g = rx_compile(c, k);
            if (c->err) return rx_none;
            int pc = rx_emit(c, RX_OP_SPLIT, 0, 0, 0, 0);
            if (pc < 0) return rx_none;
            if (n->greedy) { c->pg->in[pc].x = g.start; outs = rx_append(c->pg, outs, rx_hole(pc, 1)); }
            else { c->pg->in[pc].y = g.start; outs = rx_append(c->pg, outs, rx_hole(pc, 0)); }
            if (tail.start >= 0) rx_patch(c->pg, tail.holes, pc); else first = pc;
            tail = g;
        }
        if (opt > 0) {
            rx_frag o = {first, rx_append(c->pg, outs, tail.holes)};
            f = f.start < 0 ? o : rx_cat2(c, f, o);
        }
        if (f.start < 0) f = rx_empty(c);
        return f;
    }
    }
    return rx_none;
}

// ---------- analysis ----------
static int rx_nullable(rx_node *n) {
    switch (n->kind) {
    case RX_N_EMPTY: case RX_N_ASSERT: return 1;
    case RX_N_CLASS: return 0;
    case RX_N_CAT: for (int i = 0; i < n->nk; i++) if (!rx_nullable(n->kids[i])) return 0; return 1;
    case RX_N_ALT: for (int i = 0; i < n->nk; i++) if (rx_nullable(n->kids[i])) return 1; return 0;
    case RX_N_REP: return n->min == 0 || rx_nullable(n->kids[0]);
    case RX_N_GROUP: return rx_nullable(n->kids[0]);
    }
    return 1;
}
// The fewest bytes a match of n has (a bound below for classes of characters of several lengths); at most 1 << 30.
static long rx_minlen(rx_node *n) {
    long k = 0, m;
    switch (n->kind) {
    case RX_N_CLASS: {
        uint8_t b[4];
        return n->nr ? rx_enc(n->r[0].lo, b) : 0;
    }
    case RX_N_CAT: for (int i = 0; i < n->nk; i++) { k += rx_minlen(n->kids[i]); if (k > 1L << 30) k = 1L << 30; } return k;
    case RX_N_ALT:
        for (int i = 0; i < n->nk; i++) { m = rx_minlen(n->kids[i]); if (i == 0 || m < k) k = m; }
        return k;
    case RX_N_REP: k = rx_minlen(n->kids[0]) * n->min; return k > 1L << 30 ? 1L << 30 : k;
    case RX_N_GROUP: return rx_minlen(n->kids[0]);
    }
    return 0;
}
// The longest literal that every match begins with (case-sensitive classes of one code point), in buf.
static int rx_prefix(rx_node *n, uint8_t *buf, int cap, int *complete) {
    int len = 0;
    *complete = 0;
    switch (n->kind) {
    case RX_N_CLASS:
        if (n->nr == 1 && n->r[0].lo == n->r[0].hi) {
            uint8_t b[4];
            int k = rx_enc(n->r[0].lo, b);
            if (k > cap) return 0;
            memcpy(buf, b, (size_t)k);
            *complete = 1;
            return k;
        }
        return 0;
    case RX_N_CAT:
        for (int i = 0; i < n->nk; i++) {
            int comp;
            int k = rx_prefix(n->kids[i], buf + len, cap - len, &comp);
            len += k;
            if (!comp) return len;
        }
        *complete = 1;
        return len;
    case RX_N_GROUP: return rx_prefix(n->kids[0], buf, cap, complete);
    case RX_N_REP:
        if (n->min >= 1) { int comp; int k = rx_prefix(n->kids[0], buf, cap, &comp); *complete = comp && n->max == 1; return k; }
        return 0;
    case RX_N_EMPTY: *complete = 1; return 0;
    }
    return 0;
}
// The bytes a match can begin with, if the pattern cannot match empty text; returns 0 when unknown.
static int rx_first(rx_node *n, uint8_t *set) {
    switch (n->kind) {
    case RX_N_CLASS:
        for (int i = 0; i < n->nr; i++) {
            uint8_t a[4], b[4];
            rx_enc(n->r[i].lo, a); rx_enc(n->r[i].hi, b);
            if (n->r[i].hi < 0x80) for (uint32_t x = n->r[i].lo; x <= n->r[i].hi; x++) set[x >> 3] |= (uint8_t)(1 << (x & 7));
            else if (n->r[i].lo < 0x80) return 0; // mixes ASCII with longer characters: rare, not worth it
            else for (unsigned x = a[0]; x <= b[0]; x++) set[x >> 3] |= (uint8_t)(1 << (x & 7));
        }
        return 1;
    case RX_N_CAT:
        for (int i = 0; i < n->nk; i++) {
            if (n->kids[i]->kind == RX_N_ASSERT || n->kids[i]->kind == RX_N_EMPTY) continue;
            if (!rx_first(n->kids[i], set)) return 0;
            if (!rx_nullable(n->kids[i])) return 1;
        }
        return 0;
    case RX_N_ALT: for (int i = 0; i < n->nk; i++) if (!rx_first(n->kids[i], set)) return 0; return 1;
    case RX_N_REP: return n->min >= 1 && rx_first(n->kids[0], set);
    case RX_N_GROUP: return rx_first(n->kids[0], set);
    }
    return 0;
}

// Whether some class in the tree contains code point cp.
static int rx_reads(rx_node *n, uint32_t cp) {
    if (n->kind == RX_N_CLASS) {
        for (int i = 0; i < n->nr; i++) if (n->r[i].lo <= cp && cp <= n->r[i].hi) return 1;
        return 0;
    }
    for (int i = 0; i < n->nk; i++) if (rx_reads(n->kids[i], cp)) return 1;
    return 0;
}

// ---------- lazy DFA ----------
#ifndef RX_DFA_MEM
#define RX_DFA_MEM (8u << 20) // bytes of states per DFA; when full the cache is cleared
#endif
enum { RX_S_START = 1, RX_S_NL = 2, RX_S_WORD = 4, RX_S_MATCH = 8 };
#define RX_EOT 256
// next[c] is 0 while unknown; a pointer to a special state has its lowest bit set, so that the fast loops
// need not load the state to see whether they must stop (rx_next_of gives the plain pointer).
typedef struct rx_state {
    struct rx_state *next[257];
    uint32_t hash;
    uint8_t flags;
    uint8_t special;   // the fast loop stops here: a match, no threads left, or idle with a prefilter
    int n;
    int pcs[];
} rx_state;
typedef struct {
    rx_prog *pg;
    int longest;                    // leftmost-first (0) or longest (1)
    rx_state **tab; size_t tabcap, count;
    size_t mem, memmax;
    rx_state *starts[2][8];         // [unanchored][flags]
    // work space
    int *stack; int *seen; int gen;
    int *list, *cons;
    int idle_pc;                    // a state of only this pc (the .*? loop) has not started a match
    // prefilter, used in idle states: 1 memchr of byte, 2 memmem of lit, 3 bytes in table, 4 three bytes in sets3
    // (vector code, see tn_sets3_fast in src/runtime.c)
    int pre; uint8_t byte; const uint8_t *lit; int litn; uint8_t table[256];
    uint8_t sets3[3][256], tab3[6][16];
    long stop;                      // forward runs: where the last run stopped (no threads left, or the end)
} rx_dfa;

#define RX_STOP(t) (((uintptr_t)(t) & 1) | !(t)) // unknown or special
static inline struct rx_state *rx_next_of(struct rx_state *s, int c) { return (struct rx_state *)((uintptr_t)s->next[c] & ~(uintptr_t)1); }
static int rx_isword(int c) { return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_'; }
static int rx_ctx(int prev) { // flags for a position after byte prev (or RX_EOT: at the start)
    return prev == RX_EOT ? RX_S_START : (prev == '\n' ? RX_S_NL : 0) | (rx_isword(prev) ? RX_S_WORD : 0);
}
static int rx_assert_ok(int kind, int flags, int next) {
    switch (kind) {
    case RX_A_BOT: return flags & RX_S_START;
    case RX_A_EOT: return next == RX_EOT;
    case RX_A_BOL: return flags & (RX_S_START | RX_S_NL);
    case RX_A_EOL: return next == RX_EOT || next == '\n';
    case RX_A_WORD: return !!(flags & RX_S_WORD) != (next != RX_EOT && rx_isword(next));
    case RX_A_NWORD: return !!(flags & RX_S_WORD) == (next != RX_EOT && rx_isword(next));
    }
    return 0;
}
static int rx_accepts(rx_prog *pg, rx_inst *in, int c) {
    if (c == RX_EOT) return 0;
    if (in->op == RX_OP_BYTE) return c >= in->lo && c <= in->hi;
    return in->y >= 0 && (pg->sets[in->y][c >> 3] >> (c & 7) & 1);
}

static void rx_dfa_init(rx_dfa *d, rx_prog *pg, int longest) {
    memset(d, 0, sizeof *d);
    d->pg = pg;
    d->longest = longest;
    d->memmax = RX_DFA_MEM;
    d->stack = malloc(sizeof(int) * (size_t)(pg->n + 1));
    d->seen = calloc((size_t)pg->n + 1, sizeof(int));
    d->list = malloc(sizeof(int) * (size_t)(pg->n + 1));
    d->cons = malloc(sizeof(int) * (size_t)(pg->n + 1));
    d->idle_pc = -1;
}
static void rx_dfa_clear(rx_dfa *d) {
    for (size_t i = 0; i < d->tabcap; i++) free(d->tab[i]);
    memset(d->tab, 0, sizeof *d->tab * d->tabcap);
    d->count = 0; d->mem = 0;
    memset(d->starts, 0, sizeof d->starts);
}
static void rx_dfa_free(rx_dfa *d) {
    if (d->tab) rx_dfa_clear(d);
    free(d->tab); free(d->stack); free(d->seen); free(d->list); free(d->cons);
}
static uint32_t rx_hash(const int *pcs, int n, int flags) {
    uint32_t h = 2166136261u ^ (uint32_t)flags;
    for (int i = 0; i < n; i++) { h ^= (uint32_t)pcs[i]; h *= 16777619u; }
    return h;
}
// The state with these pcs and flags, made if new. Returns 0 when the cache is full (the caller clears it).
static rx_state *rx_intern(rx_dfa *d, const int *pcs, int n, int flags) {
    if (!d->pg->asserts) flags &= RX_S_MATCH;
    uint32_t h = rx_hash(pcs, n, flags);
    if (d->tabcap) {
        size_t i = h & (d->tabcap - 1);
        for (rx_state *s; (s = d->tab[i]); i = (i + 1) & (d->tabcap - 1))
            if (s->hash == h && s->flags == flags && s->n == n && !memcmp(s->pcs, pcs, sizeof(int) * (size_t)n)) return s;
    }
    size_t size = sizeof(rx_state) + sizeof(int) * (size_t)n;
    if (d->mem + size > d->memmax) return 0;
    if ((d->count + 1) * 2 > d->tabcap) {
        size_t cap = d->tabcap ? d->tabcap * 2 : 256;
        rx_state **t = calloc(cap, sizeof *t);
        for (size_t i = 0; i < d->tabcap; i++) if (d->tab[i]) {
            size_t j = d->tab[i]->hash & (cap - 1);
            while (t[j]) j = (j + 1) & (cap - 1);
            t[j] = d->tab[i];
        }
        free(d->tab);
        d->tab = t; d->tabcap = cap;
    }
    rx_state *s = calloc(1, size);
    if (!s) return 0;
    s->hash = h; s->flags = (uint8_t)flags; s->n = n;
    memcpy(s->pcs, pcs, sizeof(int) * (size_t)n);
    s->special = (flags & RX_S_MATCH) || !n || (d->pre && n == 1 && pcs[0] == d->idle_pc);
    size_t i = h & (d->tabcap - 1);
    while (d->tab[i]) i = (i + 1) & (d->tabcap - 1);
    d->tab[i] = s;
    d->count++;
    d->mem += size;
    return s;
}
// Follows empty moves from pc in priority order; adds the instructions that read a byte to d->cons.
// Returns 1 if it reached MATCH; in leftmost-first mode it then stops, so lower priorities are cut.
static int rx_closure(rx_dfa *d, int pc, int flags, int next, int *ncons) {
    rx_prog *pg = d->pg;
    int sp = 0, matched = 0;
    d->stack[sp++] = pc;
    while (sp) {
        int p = d->stack[--sp];
        if (d->seen[p] == d->gen) continue;
        d->seen[p] = d->gen;
        rx_inst *in = &pg->in[p];
        switch (in->op) {
        case RX_OP_BYTE: case RX_OP_SET: d->cons[(*ncons)++] = p; break;
        case RX_OP_SPLIT: d->stack[sp++] = in->y; d->stack[sp++] = in->x; break;
        case RX_OP_JMP: case RX_OP_SAVE: d->stack[sp++] = in->x; break;
        case RX_OP_ASSERT: if (rx_assert_ok(in->y, flags, next)) d->stack[sp++] = in->x; break;
        case RX_OP_MATCH:
            matched = 1;
            if (!d->longest) return 1;
            break;
        }
    }
    return matched;
}
static rx_state *rx_step(rx_dfa *d, rx_state *s, int c) {
    int ncons = 0, matched = 0;
    if (++d->gen == 0) { memset(d->seen, 0, sizeof(int) * (size_t)(d->pg->n + 1)); d->gen = 1; }
    for (int i = 0; i < s->n; i++) {
        if (rx_closure(d, s->pcs[i], s->flags, c, &ncons)) { matched = 1; if (!d->longest) break; }
    }
    int n = 0;
    if (c != RX_EOT) {
        if (++d->gen == 0) { memset(d->seen, 0, sizeof(int) * (size_t)(d->pg->n + 1)); d->gen = 1; }
        for (int i = 0; i < ncons; i++) {
            rx_inst *in = &d->pg->in[d->cons[i]];
            if (rx_accepts(d->pg, in, c) && d->seen[in->x] != d->gen) { d->seen[in->x] = d->gen; d->list[n++] = in->x; }
        }
    }
    int flags = (matched ? RX_S_MATCH : 0) | (c == RX_EOT ? 0 : rx_ctx(c));
    rx_state *t = rx_intern(d, d->list, n, flags);
    if (t) s->next[c] = t->special ? (rx_state *)((uintptr_t)t | 1) : t;
    return t;
}
static rx_state *rx_start(rx_dfa *d, int unanchored, int prev) {
    int flags = rx_ctx(prev);
    if (!d->pg->asserts) flags = 0;
    rx_state *s = d->starts[unanchored][flags];
    if (s) return s;
    int pc = unanchored ? d->pg->ustart : d->pg->start;
    s = rx_intern(d, &pc, 1, flags);
    d->starts[unanchored][flags] = s;
    return s;
}

// Clears the cache but keeps state s (returned anew), or 0 if even that fails.
static rx_state *rx_refill(rx_dfa *d, rx_state *s) {
    int kn = s->n, kf = s->flags;
    int *keep = malloc(sizeof(int) * (size_t)(kn + 1));
    if (!keep) return 0;
    memcpy(keep, s->pcs, sizeof(int) * (size_t)kn);
    rx_dfa_clear(d);
    s = rx_intern(d, keep, kn, kf);
    free(keep);
    return s;
}
// The bytes that can be at places 0, 1 and 2 of a match of the program, in sets[k][byte]; 0 if a match can be
// shorter than 3 bytes or the program is too big. Assertions count as passed, so the sets may be too wide, never
// too narrow.
static int rx_first3(rx_prog *pg, uint8_t sets[3][256]) {
    int n = pg->n, ok = n <= 4096;
    int *seen = calloc((size_t)n + 1, sizeof(int)), *stack = malloc(sizeof(int) * (size_t)(3 * n + 4));
    int *cur = malloc(sizeof(int) * (size_t)(n + 1)), *next = malloc(sizeof(int) * (size_t)(n + 1));
    if (!seen || !stack || !cur || !next) ok = 0;
    memset(sets, 0, 3 * 256);
    int ncur = 0, nseed = 1;
    if (ok) next[0] = pg->start;
    for (int depth = 0; ok && depth < 3; depth++) {
        // the reading instructions reached from the seeds without reading, in cur
        ncur = 0;
        int sp = 0;
        for (int k = 0; k < nseed; k++) stack[sp++] = next[k];
        while (sp && ok) {
            int pc = stack[--sp];
            if (seen[pc] == depth + 1) continue;
            seen[pc] = depth + 1;
            rx_inst *in = &pg->in[pc];
            switch (in->op) {
            case RX_OP_BYTE: case RX_OP_SET: cur[ncur++] = pc; break;
            case RX_OP_SPLIT: stack[sp++] = in->y; stack[sp++] = in->x; break;
            case RX_OP_JMP: case RX_OP_SAVE: case RX_OP_ASSERT: stack[sp++] = in->x; break;
            case RX_OP_MATCH: ok = 0; break;
            }
        }
        nseed = 0;
        for (int k = 0; ok && k < ncur; k++) {
            rx_inst *in = &pg->in[cur[k]];
            int any = 0;
            for (int c = 0; c < 256; c++) if (rx_accepts(pg, in, c)) { sets[depth][c] = 1; any = 1; }
            if (any) next[nseed++] = in->x;
        }
        if (!nseed) ok = 0;
    }
    free(seen); free(stack); free(cur); free(next);
    return ok;
}
// Where a match can begin at or after i, or to.
static long rx_skip(rx_dfa *d, const uint8_t *text, long i, long to) {
    const uint8_t *p;
    if (d->pre == 1) p = memchr(text + i, d->byte, (size_t)(to - i));
    else if (d->pre == 2) p = rx_memmem(text + i, (size_t)(to - i), d->lit, (size_t)d->litn);
    else if (d->pre == 4) return i + (long)rx_sets3(text + i, (size_t)(to - i), d->sets3, d->tab3);
    else {
        const uint8_t *t = d->table;
        while (i + 4 <= to && !(t[text[i]] | t[text[i + 1]] | t[text[i + 2]] | t[text[i + 3]])) i += 4;
        while (i < to && !t[text[i]]) i++;
        return i;
    }
    return p ? p - text : to;
}

// Lazy DFA over text[from..to) forward (dir 1) or text[to..from) backward (dir -1, from > to).
// Returns the position of the last match end seen (leftmost-first or longest), -1 for none, -2 if it gave up.
static long rx_dfa_run(rx_dfa *d, const uint8_t *text, long n, long from, long to, int dir, int unanchored) {
    long last = -1;
    int prev = dir > 0 ? (from > 0 ? text[from - 1] : RX_EOT) : (from < n ? text[from] : RX_EOT);
    rx_state *s = rx_start(d, unanchored, prev);
    if (!s) { rx_dfa_clear(d); s = rx_start(d, unanchored, prev); if (!s) return -2; }
    int resets = 0;
    long since = from, i = from;
    if (dir > 0) {
        for (;;) {
            if (s->special && s->n && !(s->flags & RX_S_MATCH)) {
                // idle: no match has started; skip to the next place where one can
                long j = rx_skip(d, text, i, to);
                if (j > i) {
                    // the state after the byte before j: still idle, with the right flags
                    rx_state *t = rx_next_of(s, text[j - 1]);
                    if (!t && !(t = rx_step(d, s, text[j - 1]))) {
                        if (++resets > 3 && i - since < 100 * (long)d->count) return -2;
                        since = i;
                        if (!(s = rx_refill(d, s))) return -2;
                        continue;
                    }
                    s = t;
                    i = j;
                }
            }
            // the fast loop: known transitions to ordinary states
            rx_state *t;
            while (i + 2 <= to) {
                t = s->next[text[i]];
                if (RX_STOP(t)) break;
                rx_state *u = t->next[text[i + 1]];
                if (RX_STOP(u)) { s = t; i++; break; }
                s = u; i += 2;
            }
            if (i >= to) break;
            t = rx_next_of(s, text[i]);
            if (!t && !(t = rx_step(d, s, text[i]))) {
                if (++resets > 3 && i - since < 100 * (long)d->count) return -2;
                since = i;
                if (!(s = rx_refill(d, s))) return -2;
                continue;
            }
            if (t->flags & RX_S_MATCH) last = i;
            if (!t->n) { d->stop = i; return last; }
            s = t;
            i++;
        }
        d->stop = to;
        int c = to < n ? text[to] : RX_EOT;
        rx_state *t = rx_next_of(s, c);
        if (!t) t = rx_step(d, s, c);
        if (!t) { rx_dfa_clear(d); return -2; }
        if (t->flags & RX_S_MATCH) last = to;
        return last;
    }
    while (i > to) {
        rx_state *t;
        while (i > to) {
            t = s->next[text[i - 1]];
            if (RX_STOP(t)) break;
            s = t; i--;
        }
        if (i <= to) break;
        int c = text[i - 1];
        t = rx_next_of(s, c);
        if (!t && !(t = rx_step(d, s, c))) {
            if (++resets > 3 && since - i < 100 * (long)d->count) return -2;
            since = i;
            if (!(s = rx_refill(d, s))) return -2;
            continue;
        }
        if (t->flags & RX_S_MATCH) last = i;
        if (!t->n) return last;
        s = t;
        i--;
    }
    int c = to > 0 ? text[to - 1] : RX_EOT;
    rx_state *t = rx_next_of(s, c);
    if (!t) t = rx_step(d, s, c);
    if (!t) { rx_dfa_clear(d); return -2; }
    if (t->flags & RX_S_MATCH) last = to;
    return last;
}

// ---------- Pike VM ----------
typedef struct { int *dense, *sparse, n; } rx_set;
typedef struct {
    rx_prog *pg; int nslots;
    rx_set a, b;
    long *caps_a, *caps_b;  // nslots per pc
    long *tc;
    int *stack;             // pairs: (pc, -1) to explore, (slot, value index) to restore
    long *vals;
} rx_pike;

static int rx_set_has(rx_set *s, int pc) { int i = s->sparse[pc]; return i < s->n && s->dense[i] == pc; }
static void rx_set_add(rx_set *s, int pc) { s->sparse[pc] = s->n; s->dense[s->n++] = pc; }

static void rx_add_thread(rx_pike *vm, rx_set *set, long *caps, int pc0, long pos, int flags, int next) {
    rx_prog *pg = vm->pg;
    int sp = 0, vp = 0;
    vm->stack[sp++] = pc0; vm->stack[sp++] = -1;
    while (sp) {
        int b = vm->stack[--sp], a = vm->stack[--sp];
        if (b >= 0) { vm->tc[a] = vm->vals[b]; vp = b; continue; } // restore a slot
        int pc = a;
        if (rx_set_has(set, pc)) continue;
        rx_set_add(set, pc);
        rx_inst *in = &pg->in[pc];
        switch (in->op) {
        case RX_OP_JMP: vm->stack[sp++] = in->x; vm->stack[sp++] = -1; break;
        case RX_OP_SPLIT:
            vm->stack[sp++] = in->y; vm->stack[sp++] = -1;
            vm->stack[sp++] = in->x; vm->stack[sp++] = -1;
            break;
        case RX_OP_SAVE:
            if (in->y < vm->nslots) {
                vm->vals[vp] = vm->tc[in->y];
                vm->stack[sp++] = in->y; vm->stack[sp++] = vp++;
                vm->tc[in->y] = pos;
            }
            vm->stack[sp++] = in->x; vm->stack[sp++] = -1;
            break;
        case RX_OP_ASSERT:
            if (rx_assert_ok(in->y, flags, next)) { vm->stack[sp++] = in->x; vm->stack[sp++] = -1; }
            break;
        default: memcpy(caps + (size_t)pc * (size_t)vm->nslots, vm->tc, sizeof(long) * (size_t)vm->nslots);
        }
    }
}

static void rx_pike_free(rx_pike *vm) {
    free(vm->a.dense); free(vm->a.sparse); free(vm->b.dense); free(vm->b.sparse);
    free(vm->caps_a); free(vm->caps_b); free(vm->tc); free(vm->stack); free(vm->vals);
}
static int rx_pike_init(rx_pike *vm, rx_prog *pg, int nslots) {
    size_t np = (size_t)pg->n + 1;
    vm->pg = pg; vm->nslots = nslots;
    vm->a.dense = malloc(sizeof(int) * np); vm->a.sparse = calloc(np, sizeof(int)); vm->a.n = 0;
    vm->b.dense = malloc(sizeof(int) * np); vm->b.sparse = calloc(np, sizeof(int)); vm->b.n = 0;
    vm->caps_a = malloc(sizeof(long) * np * (size_t)nslots);
    vm->caps_b = malloc(sizeof(long) * np * (size_t)nslots);
    vm->tc = malloc(sizeof(long) * (size_t)nslots);
    vm->stack = malloc(sizeof(int) * 8 * (np + (size_t)nslots));
    vm->vals = malloc(sizeof(long) * 2 * (np + (size_t)nslots));
    if (!vm->a.dense || !vm->a.sparse || !vm->b.dense || !vm->b.sparse || !vm->caps_a || !vm->caps_b || !vm->tc || !vm->stack || !vm->vals) {
        rx_pike_free(vm);
        memset(vm, 0, sizeof *vm);
        return 0;
    }
    return 1;
}

// Leftmost-first match in text[from..to) (to may be before n; bytes after it count only for assertions).
static int rx_pike_run(rx_pike *vmp, const uint8_t *text, long n, long from, long to, int anchored, long *out) {
    rx_pike vm = *vmp;
    rx_prog *pg = vm.pg;
    int nslots = vm.nslots;
    vm.a.n = vm.b.n = 0;
    rx_set *cl = &vm.a, *nl = &vm.b;
    long *cc = vm.caps_a, *nc = vm.caps_b;
    int matched = 0;
    for (long i = from;; i++) {
        int flags = rx_ctx(i > 0 ? text[i - 1] : RX_EOT);
        int c = i < n ? text[i] : RX_EOT;
        if (!matched && (!anchored || i == from)) {
            for (int k = 0; k < nslots; k++) vm.tc[k] = -1;
            rx_add_thread(&vm, cl, cc, pg->start, i, flags, c);
        }
        if (!cl->n) break;
        int step = i < to ? c : RX_EOT;
        nl->n = 0;
        int nflags = step == RX_EOT ? 0 : rx_ctx(step);
        int nnext = i + 1 < n ? text[i + 1] : RX_EOT;
        for (int k = 0; k < cl->n; k++) {
            int pc = cl->dense[k];
            rx_inst *in = &pg->in[pc];
            long *tcaps = cc + (size_t)pc * (size_t)nslots;
            if (in->op == RX_OP_MATCH) {
                memcpy(out, tcaps, sizeof(long) * (size_t)nslots);
                out[1] = i;
                matched = 1;
                break; // lower priorities are cut
            }
            if ((in->op == RX_OP_BYTE || in->op == RX_OP_SET) && rx_accepts(pg, in, step)) {
                memcpy(vm.tc, tcaps, sizeof(long) * (size_t)nslots);
                rx_add_thread(&vm, nl, nc, in->x, i + 1, nflags, nnext);
            }
        }
        if (i >= to) break;
        rx_set *ts = cl; cl = nl; nl = ts;
        long *tp = cc; cc = nc; nc = tp;
    }
    return matched;
}

// ---------- bounded backtracker ----------
// For the groups of a match that the DFAs already found, when the match is short: a depth-first search in
// priority order (so the first MATCH it reaches is the leftmost-first one) that marks each (pc, position) it
// visits and never visits one twice, as RE2's BitState. Linear in pattern size times match length, and much
// cheaper per byte than the Pike VM, which copies the groups of every thread.
#ifndef RX_BT_BITS
#define RX_BT_BITS (256u * 1024u) // at most this many (pc, position) pairs, else the Pike VM runs
#endif
typedef struct { int pc; int slot; long pos; } rx_bt_job; // slot >= 0: put back pos into that slot
typedef struct {
    uint64_t *seen; size_t seencap;
    rx_bt_job *stack; size_t stackcap;
    long *caps;
} rx_bt;

static void rx_bt_free(rx_bt *bt) { free(bt->seen); free(bt->stack); free(bt->caps); }

// Leftmost-first match anchored at from, in text[from..to) (bytes after to count only for assertions).
// Returns 1 found, 0 not found, -1 when it cannot run (too long, no memory): the caller runs the Pike VM.
static int rx_bt_run(rx_bt *bt, rx_prog *pg, int nslots, const uint8_t *text, long n, long from, long to, long *out) {
    size_t len = (size_t)(to - from) + 1;
    if (len > RX_BT_BITS / (size_t)pg->n) return -1;
    size_t words = ((size_t)pg->n * len + 63) / 64;
    if (words > bt->seencap) {
        uint64_t *v = realloc(bt->seen, words * sizeof *v);
        if (!v) return -1;
        bt->seen = v; bt->seencap = words;
    }
    if (!bt->caps && !(bt->caps = malloc(sizeof(long) * (size_t)nslots))) return -1;
    if (!bt->stack) {
        bt->stackcap = 64;
        if (!(bt->stack = malloc(sizeof *bt->stack * bt->stackcap))) return -1;
    }
    memset(bt->seen, 0, words * sizeof *bt->seen);
    uint64_t *seen = bt->seen;
    long *caps = bt->caps;
    for (int k = 0; k < nslots; k++) caps[k] = -1;
    size_t sp = 0;
    bt->stack[sp++] = (rx_bt_job){pg->start, -1, from};
#define RX_BT_PUSH(PC, SLOT, POS) do { \
        if (sp == bt->stackcap) { \
            rx_bt_job *ns = realloc(bt->stack, sizeof *ns * bt->stackcap * 2); \
            if (!ns) return -1; \
            bt->stack = ns; bt->stackcap *= 2; \
        } \
        bt->stack[sp++] = (rx_bt_job){PC, SLOT, POS}; \
    } while (0)
    while (sp) {
        rx_bt_job j = bt->stack[--sp];
        if (j.slot >= 0) { caps[j.slot] = j.pos; continue; }
        int pc = j.pc;
        long pos = j.pos;
        for (;;) {
            size_t bit = (size_t)pc * len + (size_t)(pos - from);
            if (seen[bit >> 6] >> (bit & 63) & 1) break;
            seen[bit >> 6] |= (uint64_t)1 << (bit & 63);
            rx_inst *in = &pg->in[pc];
            switch (in->op) {
            case RX_OP_BYTE:
                if (pos >= to || text[pos] < in->lo || text[pos] > in->hi) goto fail;
                pc = in->x; pos++;
                continue;
            case RX_OP_SET:
                if (pos >= to || !rx_accepts(pg, in, text[pos])) goto fail;
                pc = in->x; pos++;
                continue;
            case RX_OP_JMP: pc = in->x; continue;
            case RX_OP_SPLIT: RX_BT_PUSH(in->y, -1, pos); pc = in->x; continue;
            case RX_OP_SAVE:
                if (in->y < nslots) { RX_BT_PUSH(0, in->y, caps[in->y]); caps[in->y] = pos; }
                pc = in->x;
                continue;
            case RX_OP_ASSERT:
                if (!rx_assert_ok(in->y, rx_ctx(pos > 0 ? text[pos - 1] : RX_EOT), pos < n ? text[pos] : RX_EOT)) goto fail;
                pc = in->x;
                continue;
            default: // MATCH
                memcpy(out, caps, sizeof(long) * (size_t)nslots);
                out[1] = pos;
                return 1;
            }
        }
    fail:;
    }
#undef RX_BT_PUSH
    return 0;
}

// ---------- compiled patterns ----------
typedef struct rx_re {
    char *pattern; size_t plen;
    int ngroups;            // including group 0
    char **names;           // [ngroups], 0 for unnamed
    rx_prog fwd, rev;
    rx_dfa dfwd, drev;
    int nullable;
    long minlen;            // the fewest bytes a match has
    uint8_t lit[64]; int litn; int literal; // literal: the whole pattern is lit
    long *caps;
    rx_pike pike2, pikeall; // for the whole match only, and for all groups
    rx_bt bt;               // for all groups of a short match
    // An inner literal (see rx_search_inner): every match is P lit S, where P cannot read the first byte of lit.
    uint8_t ilit[64]; int ilitn; int ifails;
    rx_prog prev;           // P reversed
    rx_dfa dprev;
} rx_re;

static void rx_prog_free(rx_prog *p) { free(p->in); free(p->sets); }
static void rx_re_free(rx_re *re) {
    if (!re) return;
    free(re->pattern);
    for (int i = 0; i < re->ngroups; i++) free(re->names[i]);
    free(re->names);
    rx_dfa_free(&re->dfwd); rx_dfa_free(&re->drev);
    rx_prog_free(&re->fwd); rx_prog_free(&re->rev);
    free(re->caps);
    rx_pike_free(&re->pike2); rx_pike_free(&re->pikeall);
    rx_bt_free(&re->bt);
    if (re->ilitn) { rx_dfa_free(&re->dprev); rx_prog_free(&re->prev); }
    free(re);
}

static _Thread_local char rx_errbuf[200];

// Compiles a pattern; on error returns 0 and sets *err to a message that stays valid until the next call.
static rx_re *rx_compile_pattern(const char *pat, size_t plen, const char **err) {
    rx_parser ps = {0};
    ps.p = (const unsigned char *)pat; ps.end = ps.p + plen; ps.begin = ps.p;
    ps.namecap = 8; ps.names = calloc(8, sizeof(char *));
    rx_node *root = rx_parse_alt(&ps, 0);
    if (root && ps.p < ps.end && !ps.err) ps.err = "unmatched )";
    rx_re *re = 0;
    if (!ps.err) {
        re = calloc(1, sizeof *re);
        re->ngroups = ps.ngroups + 1;
        re->names = calloc((size_t)re->ngroups, sizeof(char *));
        for (int i = 1; i < re->ngroups; i++) { re->names[i] = ps.names[i]; ps.names[i] = 0; }
        // forward: .*? loop, save 0, pattern, save 1, match
        rx_comp c = {&re->fwd, 0, 0};
        int u = rx_emit(&c, RX_OP_SPLIT, 0, 0, 0, 0);
        int any = rx_emit(&c, RX_OP_SET, 0, 0, u, -2); // -2: any byte, set below
        (void)any;
        int s0 = rx_emit(&c, RX_OP_SAVE, 0, 0, 0, 0);
        rx_frag f = rx_compile(&c, root);
        int s1 = rx_emit(&c, RX_OP_SAVE, 0, 0, 0, 1);
        int m = rx_emit(&c, RX_OP_MATCH, 0, 0, 0, 0);
        if (!c.err) {
            re->fwd.in[s0].x = f.start;
            rx_patch(&re->fwd, f.holes, s1);
            re->fwd.in[s1].x = m;
            re->fwd.in[u].x = s0; re->fwd.in[u].y = any;
            re->fwd.in[any].op = RX_OP_BYTE; re->fwd.in[any].lo = 0; re->fwd.in[any].hi = 255;
            re->fwd.start = s0; re->fwd.ustart = u;
            // reverse
            rx_comp r = {&re->rev, 1, 0};
            rx_frag g = rx_compile(&r, root);
            int rm = rx_emit(&r, RX_OP_MATCH, 0, 0, 0, 0);
            if (!r.err) { rx_patch(&re->rev, g.holes, rm); re->rev.start = g.start; re->rev.ustart = g.start; }
            c.err = r.err;
        }
        if (c.err) { ps.err = c.err; rx_re_free(re); re = 0; }
        else {
            re->nullable = rx_nullable(root);
            re->minlen = rx_minlen(root);
            rx_dfa_init(&re->dfwd, &re->fwd, 0);
            re->dfwd.idle_pc = u;
            rx_dfa_init(&re->drev, &re->rev, 1);
            if (!re->nullable) {
                int complete;
                re->litn = rx_prefix(root, re->lit, (int)sizeof re->lit, &complete);
                re->literal = complete && re->litn > 0 && ps.ngroups == 0 && !re->fwd.asserts;
                uint8_t set[32] = {0};
                int k = 0;
                if (rx_first(root, set)) for (int b = 0; b < 256; b++) if (set[b >> 3] >> (b & 7) & 1) { re->dfwd.table[b] = 1; re->dfwd.byte = (uint8_t)b; k++; }
                if (re->litn >= 2) { re->dfwd.pre = 2; re->dfwd.lit = re->lit; re->dfwd.litn = re->litn; }
                else if (k == 1) re->dfwd.pre = 1;
                else if (k > 1 && k <= 16) re->dfwd.pre = 3;
                if (re->dfwd.pre == 3 && rx_sets3_vector() && rx_first3(&re->fwd, re->dfwd.sets3)) {
                    re->dfwd.pre = 4;
                    rx_sets3_tables((const uint8_t (*)[256])re->dfwd.sets3, re->dfwd.tab3);
                }
            }
            // an inner literal, when there is no good prefilter: the first literal of at least 3 bytes after the
            // first item of the top-level sequence, whose first byte (ASCII) the items before it cannot read
            if (!re->literal && (re->dfwd.pre == 0 || re->dfwd.pre == 3) && root->kind == RX_N_CAT) {
                for (int k = 1; k < root->nk && !re->ilitn; k++) {
                    rx_node rest = {0};
                    rest.kind = RX_N_CAT; rest.kids = root->kids + k; rest.nk = root->nk - k;
                    int complete, m = rx_prefix(&rest, re->ilit, (int)sizeof re->ilit, &complete);
                    if (m < 3 || re->ilit[0] >= 0x80) continue;
                    rx_node pre = {0};
                    pre.kind = RX_N_CAT; pre.kids = root->kids; pre.nk = k;
                    if (rx_reads(&pre, re->ilit[0])) continue;
                    rx_comp r = {&re->prev, 1, 0};
                    rx_frag g = rx_compile(&r, &pre);
                    int rm = rx_emit(&r, RX_OP_MATCH, 0, 0, 0, 0);
                    if (r.err) { rx_prog_free(&re->prev); memset(&re->prev, 0, sizeof re->prev); continue; }
                    rx_patch(&re->prev, g.holes, rm);
                    re->prev.start = re->prev.ustart = g.start;
                    rx_dfa_init(&re->dprev, &re->prev, 1);
                    re->ilitn = m;
                }
            }
            re->caps = malloc(sizeof(long) * 2 * (size_t)re->ngroups);
            if (!rx_pike_init(&re->pike2, &re->fwd, 2) || !rx_pike_init(&re->pikeall, &re->fwd, 2 * re->ngroups) || !re->caps) {
                ps.err = "out of memory";
                rx_re_free(re);
                re = 0;
                goto done;
            }
            re->pattern = malloc(plen + 1);
            memcpy(re->pattern, pat, plen); re->pattern[plen] = 0;
            re->plen = plen;
        }
    }
done:
    for (int i = 1; i <= ps.ngroups; i++) if (ps.names && ps.names[i]) free(ps.names[i]);
    free(ps.names);
    for (int i = 0; i < ps.nall; i++) { free(ps.all[i]->r); free(ps.all[i]->kids); free(ps.all[i]); }
    free(ps.all);
    if (ps.err) {
        long at = (long)(ps.p - ps.begin);
        snprintf(rx_errbuf, sizeof rx_errbuf, "%s (at byte %ld)", ps.err, at);
        *err = rx_errbuf;
    }
    return re;
}

// Finds the leftmost-first match in text[start..n). Fills caps with 2 positions per group (-1 for groups that
// did not take part) when want_groups, else only caps[0], caps[1]. Returns 1 if found.
static int rx_search1(rx_re *re, const uint8_t *text, long n, long start, int want_groups, long *caps);
static int rx_search_inner(rx_re *re, const uint8_t *text, long n, long start, int want_groups, long *caps);
static int rx_search(rx_re *re, const uint8_t *text, long n, long start, int want_groups, long *caps) {
    // An empty match inside a UTF-8 character is not reported; the search goes on at the next character.
    // (Only empty matches can be there: every class reads whole characters.)
    for (;;) {
        if (!rx_search1(re, text, n, start, want_groups, caps)) return 0;
        long p = caps[0];
        if (caps[1] != p || p >= n || (text[p] & 0xC0) != 0x80) return 1;
        start = p + 1;
        while (start < n && (text[start] & 0xC0) == 0x80) start++;
    }
}
// The groups of the match text[s..e) into caps.
static int rx_groups_of(rx_re *re, const uint8_t *text, long n, long s, long e, int want_groups, long *caps) {
    if (want_groups && re->ngroups > 1) {
        int r = rx_bt_run(&re->bt, &re->fwd, 2 * re->ngroups, text, n, s, e, caps);
        return r >= 0 ? r : rx_pike_run(&re->pikeall, text, n, s, e, 1, caps);
    }
    caps[0] = s; caps[1] = e;
    return 1;
}
// Search by the inner literal, as the "reverse inner" search of Rust's regex crate: find the literal with memmem
// at q, run P reversed back from q to find the leftmost start x, then the whole pattern forward from x. This
// gives the leftmost-first match because P cannot read the first byte of the literal: so the first time the
// literal occurs at or after the start of a match is where that match's P ends, and every earlier occurrence
// lies before the match starts. Returns -1 when it gives up (DFA cache, or it would scan text again and again);
// the caller then searches the usual way.
static int rx_search_inner(rx_re *re, const uint8_t *text, long n, long start, int want_groups, long *caps) {
    long low = start, from = start, stop = -1;
    for (;;) {
        const uint8_t *p = rx_memmem(text + from, (size_t)(n - from), re->ilit, (size_t)re->ilitn);
        if (!p) return 0;
        long q = p - text;
        if (q < stop) { re->ifails++; return -1; } // the last forward run passed here: quadratic
        long x = rx_dfa_run(&re->dprev, text, n, q, low, -1, 0);
        if (x == -2) return -1;
        if (x >= 0) {
            long e = rx_dfa_run(&re->dfwd, text, n, x, n, 1, 0);
            if (e == -2) return -1;
            if (e >= 0) return rx_groups_of(re, text, n, x, e, want_groups, caps);
            stop = re->dfwd.stop;
        }
        low = q + 1;
        from = q + 1;
    }
}
static int rx_search1(rx_re *re, const uint8_t *text, long n, long start, int want_groups, long *caps) {
    if (start > n) return 0;
    if (re->literal) {
        const uint8_t *p = re->litn == 1 ? memchr(text + start, re->lit[0], (size_t)(n - start))
                                         : rx_memmem(text + start, (size_t)(n - start), re->lit, (size_t)re->litn);
        if (!p) return 0;
        caps[0] = p - text; caps[1] = caps[0] + re->litn;
        return 1;
    }
    rx_pike *vm = want_groups ? &re->pikeall : &re->pike2;
    if (re->ilitn && re->ifails < 8) {
        int r = rx_search_inner(re, text, n, start, want_groups, caps);
        if (r >= 0) return r;
    }
    long e = rx_dfa_run(&re->dfwd, text, n, start, n, 1, 1);
    if (e == -1) return 0;
    if (e == -2) return rx_pike_run(vm, text, n, start, n, 0, caps);
    long s = rx_dfa_run(&re->drev, text, n, e, start, -1, 0);
    if (s < 0) return rx_pike_run(vm, text, n, start, n, 0, caps);
    if (want_groups && re->ngroups > 1) {
        int r = rx_bt_run(&re->bt, &re->fwd, 2 * re->ngroups, text, n, s, e, caps);
        return r >= 0 ? r : rx_pike_run(vm, text, n, s, e, 1, caps);
    }
    caps[0] = s; caps[1] = e;
    return 1;
}

// ---------- cache of compiled patterns, one per thread ----------
#define RX_CACHE 64
static _Thread_local rx_re *rx_cache[RX_CACHE];
static _Thread_local rx_re *rx_last;

static uint32_t rx_strhash(const char *s, size_t n) {
    uint32_t h = 2166136261u;
    for (size_t i = 0; i < n; i++) { h ^= (uint8_t)s[i]; h *= 16777619u; }
    return h;
}
// The compiled pattern, from the cache if it was used before. 0 and a message in *err if it is not valid.
static rx_re *rx_get(const char *pat, size_t plen, const char **err) {
    rx_re *re = rx_last;
    if (re && re->plen == plen && !memcmp(re->pattern, pat, plen)) return re;
    uint32_t h = rx_strhash(pat, plen) & (RX_CACHE - 1);
    re = rx_cache[h];
    if (!re || re->plen != plen || memcmp(re->pattern, pat, plen)) {
        rx_re *nre = rx_compile_pattern(pat, plen, err);
        if (!nre) return 0;
        if (re == rx_last) rx_last = 0;
        rx_re_free(re);
        rx_cache[h] = re = nre;
    }
    rx_last = re;
    return re;
}

// ---------- operations on whole texts ----------
// The next match at or after *pos, following the rules of Rust's regex crate for empty matches: an empty match
// right after the end of the previous match is skipped, and the search then goes on one character later.
// *pos and *last_end carry the state between calls; start with *pos = 0, *last_end = -1.
static int rx_next(rx_re *re, const uint8_t *text, long n, long *pos, long *last_end, int want_groups, long *caps) {
    for (;;) {
        if (*pos > n) return 0;
        if (!rx_search(re, text, n, *pos, want_groups, caps)) { *pos = n + 1; return 0; }
        if (caps[0] == caps[1] && caps[1] == *last_end) {
            // skip one UTF-8 character
            long p = caps[0];
            if (p >= n) { *pos = n + 1; return 0; }
            p++;
            while (p < n && (text[p] & 0xC0) == 0x80) p++;
            *pos = p;
            continue;
        }
        *last_end = caps[1];
        if (caps[0] == caps[1]) {
            long p = caps[1];
            if (p < n) { p++; while (p < n && (text[p] & 0xC0) == 0x80) p++; } else p = n + 1;
            *pos = p;
        } else *pos = caps[1];
        return 1;
    }
}

// ---------- functions for std/regex.fdg ----------
// A search keeps its results here, per thread, until std/regex.fdg takes them with fdg_regex_take.
static _Thread_local int64_t *rx_out;
static _Thread_local size_t rx_outn, rx_outcap;

static int rx_keep(const long *caps, int k) {
    if (k < 0 || (size_t)k > SIZE_MAX / sizeof *rx_out - rx_outn) return 0;
    if (rx_outn + (size_t)k > rx_outcap) {
        size_t cap = rx_outcap ? rx_outcap : 256;
        while (cap < rx_outn + (size_t)k) cap = cap > SIZE_MAX / sizeof *rx_out / 2 ? rx_outn + (size_t)k : cap * 2;
        int64_t *o = realloc(rx_out, sizeof *o * cap);
        if (!o) return 0;
        rx_out = o; rx_outcap = cap;
    }
    for (int i = 0; i < k; i++) rx_out[rx_outn++] = caps[i];
    return 1;
}

// "" if the pattern is valid, else what is wrong with it.
const char *fdg_regex_error(const char *p, int64_t plen) {
    const char *err = "";
    return rx_get(p, (size_t)plen, &err) ? "" : err;
}

// Groups of the pattern, the whole match included; 0 if it is not valid.
int32_t fdg_regex_groups(const char *p, int64_t plen) {
    const char *err;
    rx_re *re = rx_get(p, (size_t)plen, &err);
    return re ? re->ngroups : 0;
}

// Number of the group with this name, or -1.
int32_t fdg_regex_group(const char *p, int64_t plen, const char *name) {
    const char *err;
    rx_re *re = rx_get(p, (size_t)plen, &err);
    if (!re) return -1;
    for (int i = 1; i < re->ngroups; i++) if (re->names[i] && !strcmp(re->names[i], name)) return i;
    return -1;
}

// Searches s: mode 0 the first match, 1 the first match without groups, 2 all matches, 3 all matches without groups.
// Returns the number of matches, whose positions (2 per group, -1 for a group that took no part) wait for
// fdg_regex_take; -1 if the pattern is not valid, -2 without memory.
int64_t fdg_regex_run(const char *p, int64_t plen, const char *s, int64_t n, int32_t mode) {
    const char *err;
    rx_re *re = rx_get(p, (size_t)plen, &err);
    if (!re) return -1;
    rx_outn = 0;
    int groups = mode == 0 || mode == 2;
    int k = groups ? 2 * re->ngroups : 2;
    long pos = 0, last = -1;
    int64_t found = 0;
    while (rx_next(re, (const uint8_t *)s, (long)n, &pos, &last, groups, re->caps)) {
        if (!rx_keep(re->caps, k)) return -2;
        found++;
        if (mode < 2) break;
    }
    return found;
}

// Copies the positions of the last fdg_regex_run into out.
void fdg_regex_take(int64_t *out) {
    if (rx_outn) memcpy(out, rx_out, sizeof *out * rx_outn);
}

// How many matches s has, as fdg_regex_run mode 3 finds them, without keeping their positions; -1 if the pattern is
// not valid.
int64_t fdg_regex_count(const char *p, int64_t plen, const char *s, int64_t n) {
    const char *err;
    rx_re *re = rx_get(p, (size_t)plen, &err);
    if (!re) return -1;
    long pos = 0, last = -1;
    int64_t found = 0;
    while (rx_next(re, (const uint8_t *)s, (long)n, &pos, &last, 0, re->caps)) found++;
    return found;
}

// One step of a scan: the next match of s from st[0] (st[1] is the end of the last match, -1 at first). Writes its
// positions, 2 per group, to st[2...] and returns 1; 0 at the end, -1 if the pattern is not valid. st has room for
// 2 + 2 * groups.
int32_t fdg_regex_step(const char *p, int64_t plen, const char *s, int64_t n, int64_t *st) {
    const char *err;
    rx_re *re = rx_get(p, (size_t)plen, &err);
    if (!re) return -1;
    long pos = (long)st[0], last = (long)st[1];
    int r = rx_next(re, (const uint8_t *)s, (long)n, &pos, &last, re->ngroups > 1, re->caps);
    st[0] = pos; st[1] = last;
    if (!r) return 0;
    for (int i = 0; i < 2 * re->ngroups; i++) st[2 + i] = re->caps[i];
    return 1;
}

// regex.replace with a `to` without groups: s with every match (as fdg_regex_run mode 3 finds them) replaced by to,
// written once into a text of its own. When to is no longer than the shortest match the result fits in the length
// of s, and is written while searching; else the positions are kept first and the result made in its exact length.
// Without any match: "" and fdg_regex_same() is 1 (std/regex.fdg gives back s itself). The pattern is valid.
static _Thread_local int rx_same;
int32_t fdg_regex_same(void) { return rx_same; }
char *tn_module_room(int64_t n);
void tn_module_room_end(char *p, int64_t k);
const char *fdg_regex_replace(const char *p, int64_t plen, const char *s, int64_t n, const char *to, int64_t tn) {
    const char *err;
    rx_re *re = rx_get(p, (size_t)plen, &err);
    const uint8_t *t = (const uint8_t *)s;
    long pos = 0, last = -1;
    rx_same = 0;
    if (!re || !rx_next(re, t, (long)n, &pos, &last, 0, re->caps)) { rx_same = 1; return ""; }
    long a = re->caps[0], b = re->caps[1];
    if (tn <= re->minlen) {
        char *o = tn_module_room(n), *w = o;
        long from = 0;
        do {
            if (b - a < tn) goto exact; // never so when minlen is right; but the room must not overflow
            memcpy(w, s + from, (size_t)(a - from)); w += a - from;
            memcpy(w, to, (size_t)tn); w += tn;
            from = b;
            if (!rx_next(re, t, (long)n, &pos, &last, 0, re->caps)) break;
            a = re->caps[0]; b = re->caps[1];
        } while (1);
        memcpy(w, s + from, (size_t)(n - from)); w += n - from;
        tn_module_room_end(o, w - o);
        return o;
    }
    if (0) {
    exact: // from the start again, with the positions kept
        pos = 0; last = -1;
        rx_next(re, t, (long)n, &pos, &last, 0, re->caps);
        a = re->caps[0]; b = re->caps[1];
    }
    rx_outn = 0;
    int64_t size = n;
    do {
        if (!rx_keep(re->caps, 2)) { rx_same = 2; return ""; }
        size += tn - (b - a);
        if (!rx_next(re, t, (long)n, &pos, &last, 0, re->caps)) break;
        a = re->caps[0]; b = re->caps[1];
    } while (1);
    char *o = tn_module_room(size), *w = o;
    long from = 0;
    for (size_t i = 0; i < rx_outn; i += 2) {
        memcpy(w, s + from, (size_t)(rx_out[i] - from)); w += rx_out[i] - from;
        memcpy(w, to, (size_t)tn); w += tn;
        from = (long)rx_out[i + 1];
    }
    memcpy(w, s + from, (size_t)(n - from));
    rx_outn = 0;
    return o;
}
