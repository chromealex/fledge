// The deflate compressor (RFC 1951): matches from hash chains, Huffman codes, blocks. See deflate.h.
// Part of the runtime library only. Little-endian machines only, as all that Fledge runs on.
// Any bytes left in the tables by earlier data are harmless: a place found there is only a guess, its distance is
// checked against the bytes that may be used, and the bytes themselves are compared.
#include "deflate.h"
#include <stdlib.h>
#include <string.h>

#define DF_WINDOW 32768
#define DF_MASK (DF_WINDOW - 1)
#define DF_IN static inline __attribute__((always_inline))

DF_IN uint32_t df_r32(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
DF_IN uint64_t df_r64(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }

/* ---- output ---- */
void fdg_df_room(fdg_df_buf *o, size_t more) {
    if (o->bad || o->n + more <= o->cap) return;
    size_t cap = o->cap ? o->cap : 256;
    while (cap < o->n + more) cap += cap / 2 + 64;
    uint8_t *p = realloc(o->p, cap);
    if (!p) { free(o->p); memset(o, 0, sizeof *o); o->bad = 1; return; }
    o->p = p; o->cap = cap;
}
// At most 32 bits; the caller makes room.
DF_IN void df_put(fdg_df_buf *o, uint32_t v, int n) {
    o->bits |= (uint64_t)v << o->nb;
    o->nb += n;
    while (o->nb >= 8) { o->p[o->n++] = (uint8_t)o->bits; o->bits >>= 8; o->nb -= 8; }
}
void fdg_df_align(fdg_df_buf *o) {
    fdg_df_room(o, 8);
    if (o->bad) return;
    if (o->nb) df_put(o, 0, 8 - o->nb);
}

/* ---- codes ---- */
static const uint16_t df_lbase[29] = { 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258 };
static const uint8_t df_lextra[29] = { 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0 };
static const uint16_t df_dbase[30] = { 1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577 };
DF_IN int df_log(uint32_t v) { return 31 - __builtin_clz(v); }  // v > 0
DF_IN int df_dsym(uint32_t d) {
    if (d <= 2) return (int)d - 1;
    int b = df_log(d - 1);
    return 2 * b + (int)((d - 1) >> (b - 1) & 1);
}
DF_IN int df_dextra(int sym) { return sym < 4 ? 0 : (sym - 2) >> 1; }
DF_IN int df_lsym(uint32_t len) {  // 0 to 28
    if (len < 11) return (int)len - 3;
    if (len == 258) return 28;
    int b = df_log(len - 3);
    return 4 * (b - 1) + (int)((len - 3) >> (b - 2) & 3);
}

// Code lengths of at most `limit` bits for n symbols with these counts (0: unused): a Huffman tree, then the
// overflow moved down when it is too deep (as in zlib).
static void df_lengths(const uint32_t *count, int n, int limit, uint8_t *len) {
    uint64_t key[288];
    uint32_t w[576];
    uint16_t parent[576];
    uint8_t depth[576];
    int m = 0;
    memset(len, 0, (size_t)n);
    for (int i = 0; i < n; i++) if (count[i]) key[m++] = (uint64_t)count[i] << 16 | (unsigned)i;
    if (m == 0) return;
    if (m == 1) { len[key[0] & 0xffff] = 1; return; }
    for (int gap = m > 40 ? 40 : m > 13 ? 13 : 4; gap; gap = gap == 40 ? 13 : gap == 13 ? 4 : gap == 4 ? 1 : 0)
        for (int i = gap; i < m; i++) {
            uint64_t k = key[i];
            int j = i;
            for (; j >= gap && key[j - gap] > k; j -= gap) key[j] = key[j - gap];
            key[j] = k;
        }
    // two queues: leaves in order, then inner nodes in the order made
    for (int i = 0; i < m; i++) w[i] = (uint32_t)(key[i] >> 16);
    int leaf = 0, inner = m, made = m;
    for (int k = 0; k < m - 1; k++) {
        int a = leaf < m && (inner >= made || w[leaf] <= w[inner]) ? leaf++ : inner++;
        int b = leaf < m && (inner >= made || w[leaf] <= w[inner]) ? leaf++ : inner++;
        w[made] = w[a] + w[b];
        parent[a] = parent[b] = (uint16_t)made++;
    }
    int bl[16] = { 0 };
    depth[made - 1] = 0;
    for (int i = made - 2; i >= 0; i--) {  // deeper than 200 counts as 200: it is cut to the limit anyway
        depth[i] = (uint8_t)(depth[parent[i]] < 200 ? depth[parent[i]] + 1 : 200);
        if (i < m) bl[depth[i] > limit ? limit : depth[i]]++;
    }
    uint32_t total = 0;  // the Kraft sum must be 1
    for (int b = 1; b <= limit; b++) total += (uint32_t)bl[b] << (limit - b);
    while (total > 1u << limit) {
        int b = limit - 1;
        while (!bl[b]) b--;
        bl[b]--; bl[b + 1] += 2; bl[limit]--;
        total--;
    }
    int i = 0;  // the rarest symbols get the longest codes
    for (int b = limit; b > 0; b--)
        for (int k = 0; k < bl[b]; k++) len[key[i++] & 0xffff] = (uint8_t)b;
}
// Canonical codes, with their bits reversed, as they are written lowest bit first.
static void df_codes(const uint8_t *len, int n, uint16_t *code) {
    unsigned bl[16] = { 0 }, next[16], c = 0;
    for (int i = 0; i < n; i++) bl[len[i]]++;
    bl[0] = 0;
    for (int b = 1; b < 16; b++) { c = (c + bl[b - 1]) << 1; next[b] = c; }
    for (int i = 0; i < n; i++) {
        unsigned v = len[i] ? next[len[i]]++ : 0;
        v = (v & 0x5555) << 1 | (v >> 1 & 0x5555);
        v = (v & 0x3333) << 2 | (v >> 2 & 0x3333);
        v = (v & 0x0f0f) << 4 | (v >> 4 & 0x0f0f);
        v = (v & 0x00ff) << 8 | v >> 8;
        code[i] = (uint16_t)(v >> (16 - len[i]));
    }
}

// The code lengths of both alphabets as one list, with runs coded as 16, 17, 18.
typedef struct { uint8_t sym[320], extra[320], len[19]; uint16_t code[19]; int n, nlit, ndist, nlen; uint32_t bits; } df_head;
static const uint8_t df_order[19] = { 16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15 };
static void df_head_make(const fdg_df_codes *c, df_head *h) {
    uint8_t all[320];
    uint32_t count[19] = { 0 };
    int nl = 286, nd = 30, k = 0;
    while (nl > 257 && !c->len[nl - 1]) nl--;
    while (nd > 1 && !c->dlen[nd - 1]) nd--;
    memcpy(all, c->len, (size_t)nl);
    memcpy(all + nl, c->dlen, (size_t)nd);
    for (int a = 0, n = nl + nd; a < n;) {
        int v = all[a], r = 1, use = 1, sym = v, x = 0;
        while (a + r < n && all[a + r] == v) r++;
        if (v == 0 && r >= 3) {
            use = r > 138 ? 138 : r;
            sym = use >= 11 ? 18 : 17;
            x = use - (use >= 11 ? 11 : 3);
        } else if (v && k && a && all[a - 1] == v && r >= 3) {
            use = r > 6 ? 6 : r;
            if (r - use == 1 || r - use == 2) use = r - 3 >= 3 ? r - 3 : use;  // 7 = 4 + 3, 8 = 5 + 3
            sym = 16; x = use - 3;
        }
        h->sym[k] = (uint8_t)sym; h->extra[k++] = (uint8_t)x;
        count[sym]++;
        a += use;
    }
    h->n = k; h->nlit = nl; h->ndist = nd;
    df_lengths(count, 19, 7, h->len);
    df_codes(h->len, 19, h->code);
    h->nlen = 19;
    while (h->nlen > 4 && !h->len[df_order[h->nlen - 1]]) h->nlen--;
    h->bits = 17 + 3 * (uint32_t)h->nlen + 2 * count[16] + 3 * count[17] + 7 * count[18];
    for (int i = 0; i < 19; i++) h->bits += count[i] * h->len[i];
}

static void df_fixed(fdg_df_codes *c) {
    for (int i = 0; i < 288; i++) c->len[i] = i < 144 ? 8 : i < 256 ? 9 : i < 280 ? 7 : 8;
    memset(c->dlen, 5, 32);
    df_codes(c->len, 288, c->code);
    df_codes(c->dlen, 32, c->dcode);
    c->fixed = 1;
}
uint64_t fdg_df_cost(const fdg_df_stats *s, fdg_df_codes *c) {
    uint32_t lit[288], dist[32];
    memcpy(lit, s->lit, sizeof lit);
    memcpy(dist, s->dist, sizeof dist);
    lit[256] = 1;
    uint64_t fixed = s->extra + 3, own = s->extra;
    int used = 0;
    for (int i = 0; i < 30; i++) used += dist[i] != 0;
    for (int i = 0; i < 2 && used < 2; i++) if (!dist[i]) { dist[i] = 1; used++; }  // some readers want two codes
    memset(c->len + 286, 0, 2);
    memset(c->dlen + 30, 0, 2);
    df_lengths(lit, 286, 15, c->len);
    df_lengths(dist, 30, 15, c->dlen);
    for (int i = 0; i < 286; i++) {
        own += (uint64_t)lit[i] * c->len[i];
        fixed += (uint64_t)lit[i] * (i < 144 ? 8u : i < 256 ? 9u : i < 280 ? 7u : 8u);
    }
    for (int i = 0; i < 30; i++) { own += (uint64_t)s->dist[i] * c->dlen[i]; fixed += 5 * (uint64_t)s->dist[i]; }
    df_head h;
    df_head_make(c, &h);
    own += h.bits;
    if (fixed <= own) { df_fixed(c); return fixed; }
    c->fixed = 0;
    df_codes(c->len, 288, c->code);
    df_codes(c->dlen, 32, c->dcode);
    return own;
}
void fdg_df_add(fdg_df_stats *to, const fdg_df_stats *s) {
    for (int i = 0; i < 288; i++) to->lit[i] += s->lit[i];
    for (int i = 0; i < 32; i++) to->dist[i] += s->dist[i];
    to->extra += s->extra; to->tokens += s->tokens; to->symbols += s->symbols; to->bytes += s->bytes;
}

/* ---- tokens ----
   Up to three literals: the bytes, and their number in bits 24 and 25. A match: 1 << 31 | length << 16 | distance - 1. */
#define DF_MATCH 0x80000000u
void fdg_df_block(fdg_df_buf *o, const uint32_t *tok, size_t tokens, const fdg_df_codes *c, int last) {
    fdg_df_room(o, 512 + tokens * 7);  // a match has at most 48 bits, three literals 45
    if (o->bad) return;
    df_put(o, (uint32_t)(last != 0) | (c->fixed ? 1u : 2u) << 1, 3);
    if (!c->fixed) {
        df_head h;
        df_head_make(c, &h);
        df_put(o, (uint32_t)(h.nlit - 257) | (uint32_t)(h.ndist - 1) << 5 | (uint32_t)(h.nlen - 4) << 10, 14);
        for (int k = 0; k < h.nlen; k++) df_put(o, h.len[df_order[k]], 3);
        for (int k = 0; k < h.n; k++) {
            int s = h.sym[k];
            df_put(o, h.code[s], h.len[s]);
            if (s >= 16) df_put(o, h.extra[k], s == 16 ? 2 : s == 17 ? 3 : 7);
        }
    }
    // code and length in one word; the extra bits of a length are part of its code here
    uint32_t lit[256], len[259];
    for (int i = 0; i < 256; i++) lit[i] = (uint32_t)c->code[i] | (uint32_t)c->len[i] << 24;
    for (int s = 0; s < 29; s++)
        for (uint32_t x = 0, v = df_lbase[s], e = s == 28 ? 1 : s == 27 ? 31 : 1u << df_lextra[s]; x < e; x++)
            len[v + x] = ((uint32_t)c->code[257 + s] | x << c->len[257 + s]) | (uint32_t)(c->len[257 + s] + df_lextra[s]) << 24;
    uint64_t bits = o->bits;
    unsigned nb = (unsigned)o->nb;
    uint8_t *w = o->p + o->n;
#define DF_ADD(v, n) bits |= (uint64_t)(v) << nb; nb += (n);
#define DF_FLUSH memcpy(w, &bits, 8); w += nb >> 3; bits >>= nb & 56; nb &= 7;
    for (size_t k = 0; k < tokens; k++) {
        uint32_t t = tok[k];
        if (t & DF_MATCH) {
            uint32_t e = len[t >> 16 & 511], d = t & 0xffff;
            int s = df_dsym(d + 1);
            DF_ADD(e & 0xffffff, e >> 24)
            DF_ADD(c->dcode[s], c->dlen[s])
            DF_ADD(d + 1 - df_dbase[s], (unsigned)df_dextra(s))
        } else {
            uint32_t a = lit[t & 255], b = lit[t >> 8 & 255], e = lit[t >> 16 & 255], n = t >> 24;
            DF_ADD(a & 0xffffff, a >> 24)
            if (n > 1) { DF_ADD(b & 0xffffff, b >> 24) }
            if (n > 2) { DF_ADD(e & 0xffffff, e >> 24) }
        }
        DF_FLUSH
    }
    DF_ADD(c->code[256], c->len[256])
    DF_FLUSH
    o->n = (size_t)(w - o->p);
    o->bits = bits;
    o->nb = (int)nb;
}

/* ---- matcher ---- */
#define DF_STEP 2048  // symbols after which the search is set anew, see df_learn
#define DF_BETTER 2
#define DF_SKIP 7   // after 1 << DF_SKIP literals the search takes larger steps
#define DF_BYTE 4
#define DF_MIX 4
#define DF_ON 2
#define DF_LEN 8   // what a match costs besides its distance, in bits: see df_pays
#define DF_FAR3(lit) (3 * (lit) / 16 - 9)  // a match of 3 bytes pays up to 2 to this power away
struct fdg_df {
    int hbits, h3bits, depth, nice, lazy;
    int least, most, pay; // depth, the steps of a search, moves between least and most: see df_learn
    int rate;             // at most about this many steps per byte of input, in 1/4
    uint32_t steps;       // since the last df_learn
    uint32_t late, gain;  // steps in the second halves of searches, and bytes that matches grew there
    int lit;       // about what a literal costs, in 1/16 bit: from the tokens before
    uint32_t pos;  // of the next byte; only its lowest 16 bits are in the tables
    size_t back;   // bytes before it that may be used
    uint16_t *head, *head3, *prev;
};
// Per level: the steps of a search at the start, the fewest and the most; a match of `nice` bytes ends a search; after
// one shorter than `lazy` the next byte is tried too; pay: steps that one byte more is worth (a literal of
// 5.3 bits); rate: steps per byte of input, in 1/4.
static const struct { uint16_t depth, least, most, nice, lazy, pay, rate; } df_level[10] = {
    { 1, 1, 1, 8, 0, 0, 4 }, { 3, 2, 6, 16, 0, 5, 4 }, { 5, 3, 12, 24, 0, 8, 6 }, { 8, 4, 24, 32, 8, 10, 8 }, { 12, 6, 48, 48, 16, 14, 8 }, { 24, 8, 120, 80, 32, 20, 3 },
    { 40, 12, 400, 130, 40, 30, 32 }, { 60, 20, 480, 200, 80, 60, 32 }, { 120, 40, 1000, 258, 258, 150, 400 }, { 200, 80, 2000, 258, 258, 400, 4000 } };
fdg_df *fdg_df_new(int level, size_t size) {
    if (level < 0 || level > 9) level = 6;
    int h = 15;
    while (size && h > 8 && (size_t)1 << h >= size * 2) h--;
    size_t heads = (size_t)1 << h, heads3 = (size_t)1 << (h - 1), prevs = size && size < DF_WINDOW ? size : DF_WINDOW;
    fdg_df *m = calloc(1, sizeof *m + (heads + heads3 + prevs) * 2);
    if (!m) return 0;
    m->lit = 96; m->hbits = h; m->h3bits = h - 1;
    m->depth = df_level[level].depth; m->least = df_level[level].least; m->most = df_level[level].most; m->pay = df_level[level].pay; m->rate = df_level[level].rate; m->nice = df_level[level].nice; m->lazy = df_level[level].lazy;
    m->head = (uint16_t *)(m + 1);
    m->head3 = m->head + heads;
    m->prev = m->head3 + heads3;
    return m;
}
void fdg_df_free(fdg_df *m) { free(m); }
void fdg_df_reset(fdg_df *m) { m->back = 0; }

DF_IN size_t df_same(const uint8_t *a, const uint8_t *b, size_t k, size_t max) {
    for (; k + 8 <= max; k += 8) {
        uint64_t x = df_r64(a + k) ^ df_r64(b + k);
        if (x) return k + (size_t)(__builtin_ctzll(x) >> 3);
    }
    while (k < max && a[k] == b[k]) k++;
    return k;
}
DF_IN uint32_t df_hash4(uint32_t v, int bits) { return v * 0x9E3779B1u >> (32 - bits); }
DF_IN uint32_t df_hash3(uint32_t v, int bits) { return (v << 8) * 0x9E3779B1u >> (32 - bits); }
// about the bits saved by a match, against literals
DF_IN int df_score(size_t len, uint32_t dist) { return (int)len * DF_BYTE - df_log(dist); }
// whether a match costs less than its bytes as literals
DF_IN int df_pays(size_t len, uint32_t dist, int lit) { return (int)len * lit > 16 * (DF_LEN + df_log(dist)); }

// Puts the place of p into the tables (4 bytes can be read).
DF_IN void df_insert(fdg_df *m, const uint8_t *p, uint32_t pos) {
    uint32_t v = df_r32(p), h = df_hash4(v, m->hbits);
    m->prev[pos & DF_MASK] = m->head[h];
    m->head[h] = (uint16_t)pos;
    m->head3[df_hash3(v, m->h3bits)] = (uint16_t)pos;
}
// The longest match at p of more than `best` bytes, at most max (>= 4), or 0; also puts p into the tables.
DF_IN size_t df_find(fdg_df *m, const uint8_t *p, uint32_t pos, size_t back, size_t max, size_t best, int depth, uint32_t far3, uint32_t *dist) {
    uint32_t v = df_r32(p), h = df_hash4(v, m->hbits), h3 = df_hash3(v, m->h3bits), at = pos & 0xffff;
    uint32_t c = m->head[h], c3 = m->head3[h3], last = 0;
    uint16_t *prev = m->prev;
    prev[pos & DF_MASK] = (uint16_t)c;
    m->head[h] = m->head3[h3] = (uint16_t)pos;
    if (back > DF_WINDOW) back = DF_WINDOW;
    const int half = depth / 2, all = depth;
    size_t got = 0, nice = (size_t)m->nice < max ? (size_t)m->nice : max;
    if (best < 3) {
        uint32_t d = (at - c3) & 0xffff;
        if (d - 1 < far3 && d <= back && !((df_r32(p - d) ^ v) << 8)) { got = best = 3; *dist = d; }
        else best = 3;
    }
    for (; depth > 0 && best < max; depth--) {
        uint32_t d = (at - c) & 0xffff;
        if (d <= last || d > back) break;
        last = d;
        const uint8_t *q = p - d;
        if (df_r32(q + best - 3) == df_r32(p + best - 3) && df_r32(q) == v) {
            size_t k = df_same(p, q, 4, max);
            if (k > best) {
                if (depth <= half && df_pays(k, d, m->lit)) m->gain += (uint32_t)(k - best);
                got = best = k; *dist = d;
                if (k >= nice) break;
            }
        }
        c = prev[(pos - d) & DF_MASK];
    }
    m->steps += (uint32_t)(all - depth);
    if (depth < half) m->late += (uint32_t)(half - depth);
    return got;
}

// log2 in 1/65536, about right: integers only, so that every system makes the same bytes
DF_IN uint32_t df_log2(uint32_t v) {
    int e = df_log(v);
    uint32_t f = (uint32_t)(((uint64_t)v << 16 >> e) & 0xffff);
    return ((uint32_t)e << 16) + f + (uint32_t)((uint64_t)f * (65536 - f) >> 16) * 11 / 32;
}
// After a step: what a literal costs now (half from this step, half from before), and how deep the next searches go.
// No input makes it slow: over the steps the searches take about `rate` / 4 places per byte at most. The slowest inputs
// found by a search for them took about 90 cycles per byte at level 6 on an M3, where zlib takes over 200 on numbers.
static void df_learn(fdg_df *m, const fdg_df_stats *s) {
    uint64_t lits = 0, all = 0, sum = 0, rest = 0;
    for (int i = 0; i < 286; i++) {
        uint32_t c = s->lit[i];
        all += c;
        if (!c) continue;
        if (i < 256) { lits += c; sum += (uint64_t)c * df_log2(c); }
        else rest += (uint64_t)c * df_log2(c);
    }
    // Deeper searches while the second halves of searches still find enough, shallower ones when they do not.
    const uint64_t may = (uint64_t)s->bytes * (unsigned)m->rate / 4;
    if (m->most > m->least && s->symbols >= 256) {
        if (m->steps > may) {  // too slow on this data
            int d = (int)((uint64_t)m->depth * may / m->steps);
            m->depth = d > m->least ? d : m->least;
        } else if (m->late > (uint64_t)m->gain * (unsigned)m->pay * (unsigned)(m->lit * m->lit) / 7225) m->depth = m->depth * 3 / 4 > m->least ? m->depth * 3 / 4 : m->least;
        else m->depth = m->depth * 4 / 3 + 1 < m->most ? m->depth * 4 / 3 + 1 : m->most;
    }
    m->late = m->gain = m->steps = 0;
    if (lits < 32) return;
    int cost = (int)((lits * df_log2((uint32_t)lits) - sum) / lits >> 12), with = (int)((lits * df_log2((uint32_t)all) - sum) / lits >> 12);
    if (cost < 32) cost = 32;  // deflate cannot do much better: the end of the block needs a code too
    // Matches make literals rare and so dear, and then short matches seem to pay. Would no matches at all be smaller?
    uint64_t dists = 0, now = all * df_log2((uint32_t)all) - sum - rest;
    for (int i = 0; i < 30; i++) if (s->dist[i]) { dists += s->dist[i]; now -= (uint64_t)s->dist[i] * df_log2(s->dist[i]); }
    if (dists) now += dists * df_log2((uint32_t)dists);
    if (s->bytes * (uint64_t)(unsigned)cost / 15 < (now >> 16) + s->extra) { m->lit = (m->lit + cost) / 2; return; }
    cost = cost + (with - cost) * DF_MIX / 8;
    m->lit = (m->lit + cost) / 2;
}

static size_t df_piece(fdg_df *m, const uint8_t *d, size_t n, size_t end, size_t symbols, uint32_t *tok, fdg_df_stats *s) {
    memset(s, 0, sizeof *s);
    size_t i = 0, lit = 0, t = 0, sym = 0;
    uint32_t on = 0;
    const size_t back = m->back;
    const uint32_t pos = m->pos;
    const int far = DF_FAR3(m->lit);
    const uint32_t far3 = far < 0 ? 0 : 1u << (far > 15 ? 15 : far);
    while (i < n && sym + (i - lit) < symbols) {
        if (i + 4 > end) { i = n; break; }
        size_t max = end - i < 258 ? end - i : 258, k;
        uint32_t dist = 0;
        // a run of one byte: distance 1 costs least, also for what follows
        k = back + i && d[i] == d[(ptrdiff_t)i - 1] && df_r32(d + i) == df_r32(d + i - 1) ? df_same(d + i, d + i - 1, 4, max) : 0;
        if (k) dist = 1;
        if (k < 258) {
            const size_t seen = i;
            uint32_t dist1 = 0;
            size_t k1 = df_find(m, d + i, pos + (uint32_t)i, back + i, max, k ? k : 2, m->depth, far3, &dist1);
            if (k1 && (!k || df_score(k1, dist1) > df_score(k, dist))) { k = k1; dist = dist1; }
            if (on && k < 258 && df_r32(d + i) == df_r32(d + i - on)) {  // after a match of full length: the same distance?
                k1 = df_same(d + i, d + i - on, 4, max);
                if (!k || df_score(k1, on) > df_score(k, dist) + DF_ON) { k = k1; dist = on; }
            }
            if (!k || (k < 64 && !df_pays(k, dist, m->lit))) { i += 1 + ((i - lit) >> DF_SKIP); if (i > n) i = n; continue; }
            if ((i - lit) >> DF_SKIP) {  // bytes before it were skipped: the match may start earlier
                while (k < 258 && i > lit && back + i > dist && d[i - 1] == *(d + i - 1 - dist)) { i--; k++; }
            }
            size_t in = seen + 1;  // the places before it are in the tables
            if (dist > 1 && k < 258 && i + 5 <= end && i + 1 < n && df_r32(d + i + 1) == df_r32(d + i)) {  // a run from the next byte on?
                max = end - i - 1 < 258 ? end - i - 1 : 258;
                k1 = df_same(d + i + 1, d + i, 4, max);
                if (df_score(k1, 1) > df_score(k, dist) + DF_BETTER) { i++; k = k1; dist = 1; }
            }
            while (k < (size_t)m->lazy && i + 5 <= end && i + 1 < n) {  // a better match one byte later?
                uint32_t dist2 = 0;
                max = end - i - 1 < 258 ? end - i - 1 : 258;
                size_t k2 = df_find(m, d + i + 1, pos + (uint32_t)i + 1, back + i + 1, max, k - 1 > 2 ? k - 1 : 2, k >= 8 ? m->depth / 4 + 1 : m->depth / 2, far3, &dist2);
                in = i + 2;
                if (!k2 || df_score(k2, dist2) <= df_score(k, dist) + DF_BETTER) break;
                i++; k = k2; dist = dist2;
            }
            for (size_t e = i + k + 4 <= end ? i + k : end - 3; in < e; in++) df_insert(m, d + in, pos + (uint32_t)in);
        }
        sym += i - lit + 1;
        on = k == 258 ? dist : 0;
        for (; lit + 3 <= i; lit += 3) {
            uint32_t v = df_r32(d + lit) & 0xffffff;
            s->lit[v & 255]++; s->lit[v >> 8 & 255]++; s->lit[v >> 16]++;
            tok[t++] = v | 3u << 24;
        }
        if (lit < i) {
            uint32_t v = d[lit], c = (uint32_t)(i - lit);
            s->lit[v]++;
            if (c == 2) { v |= (uint32_t)d[lit + 1] << 8; s->lit[d[lit + 1]]++; }
            tok[t++] = v | c << 24;
        }
        tok[t++] = DF_MATCH | (uint32_t)k << 16 | (dist - 1);
        int ls = df_lsym((uint32_t)k), ds = df_dsym(dist);
        s->lit[257 + ls]++; s->dist[ds]++;
        s->extra += (unsigned)(df_lextra[ls] + df_dextra(ds));
        i += k;
        lit = i;
    }
    sym += i - lit;
    while (lit < i) {
        uint32_t c = i - lit < 3 ? (uint32_t)(i - lit) : 3, v = 0;
        for (uint32_t x = 0; x < c; x++) { v |= (uint32_t)d[lit + x] << 8 * x; s->lit[d[lit + x]]++; }
        tok[t++] = v | c << 24;
        lit += c;
    }
    s->tokens = t; s->symbols = sym; s->bytes = i;
    df_learn(m, s);
    m->pos += (uint32_t)i;
    m->back = back + i < DF_WINDOW ? back + i : DF_WINDOW;
    return i;
}

size_t fdg_df_scan(fdg_df *m, const uint8_t *d, size_t n, size_t end, size_t symbols, uint32_t *tok, fdg_df_stats *s) {
    size_t i = df_piece(m, d, n, end, symbols < DF_STEP ? symbols : DF_STEP, tok, s);
    while (i < n && s->symbols < symbols) {  // pieces, so that the search can follow the content
        fdg_df_stats p;
        size_t left = symbols - s->symbols;
        i += df_piece(m, d + i, n - i, end - i, left < DF_STEP ? left : DF_STEP, tok + s->tokens, &p);
        fdg_df_add(s, &p);
    }
    return i;
}

/* ---- blocks by content ----
   Tokens come in steps of about DF_STEP symbols. A step joins the block before it unless both with a code of their
   own are smaller (estimated from their entropy). */
#define DF_TOKENS 65536
static uint64_t df_guess(const fdg_df_stats *a, const fdg_df_stats *b) {  // bits of a and b (may be 0) as one block
    uint64_t sum = 0, all = 0, used = 0;
    for (int i = 0; i < 286; i++) {
        uint32_t c = a->lit[i] + (b ? b->lit[i] : 0);
        if (c) { sum += (uint64_t)c * df_log2(c); all += c; used++; }
    }
    uint64_t bits = all ? all * df_log2((uint32_t)all) - sum : 0;
    sum = all = 0;
    for (int i = 0; i < 30; i++) {
        uint32_t c = a->dist[i] + (b ? b->dist[i] : 0);
        if (c) { sum += (uint64_t)c * df_log2(c); all += c; used++; }
    }
    if (all) bits += all * df_log2((uint32_t)all) - sum;
    return (bits >> 16) + a->extra + (b ? b->extra : 0) + 80 + used * 3;
}
static void df_stored(fdg_df_buf *o, const uint8_t *d, size_t n, int last) {
    do {
        size_t k = n < 65535 ? n : 65535;
        fdg_df_room(o, k + 16);
        if (o->bad) return;
        df_put(o, (uint32_t)(last && k == n), 3);
        fdg_df_align(o);
        uint16_t h[2] = { (uint16_t)k, (uint16_t)~k };
        memcpy(o->p + o->n, h, 4);
        memcpy(o->p + o->n + 4, d, k);
        o->n += k + 4;
        d += k; n -= k;
    } while (n);
}
// d: the bytes of the block
static void df_out(fdg_df_buf *o, const uint8_t *d, const uint32_t *tok, const fdg_df_stats *s, int last) {
    fdg_df_codes c;
    uint64_t own = fdg_df_cost(s, &c), raw = 8 * (uint64_t)s->bytes + 42 * (uint64_t)(s->bytes / 65535 + 1);
    if (raw <= own) df_stored(o, d, s->bytes, last);
    else fdg_df_block(o, tok, s->tokens, &c, last);
}

void fdg_df_all(fdg_df_buf *o, const uint8_t *d, size_t n, int level) {
    if (level == 0 || n == 0) {
        if (n) df_stored(o, d, n, 1);
        else { fdg_df_room(o, 8); if (!o->bad) df_put(o, 3, 10); }
        fdg_df_align(o);
        return;
    }
    size_t room = n / 2 + 8 < DF_TOKENS + DF_STEP * 2 ? n / 2 + 8 : DF_TOKENS + DF_STEP * 2;
    fdg_df *m = fdg_df_new(level, n);
    uint32_t *tok = malloc(room * sizeof *tok);
    if (!m || !tok) { free(o->p); memset(o, 0, sizeof *o); o->bad = 1; goto done; }
    fdg_df_stats block, step;
    size_t from = 0, at = 0;
    uint64_t was = 0;
    memset(&block, 0, sizeof block);
    while (at < n) {
        at += fdg_df_scan(m, d + at, n - at, n - at, DF_STEP, tok + block.tokens, &step);
        if (block.symbols) {
            uint64_t one = df_guess(&step, 0), both = df_guess(&block, &step);
            if (both > was + one || block.tokens + step.tokens > DF_TOKENS) {
                df_out(o, d + from, tok, &block, 0);
                memmove(tok, tok + block.tokens, step.tokens * sizeof *tok);
                from += block.bytes;
                block = step; was = one;
            } else { fdg_df_add(&block, &step); was = both; }
        } else { block = step; was = df_guess(&step, 0); }
        if (o->bad) goto done;
    }
    df_out(o, d + from, tok, &block, 1);
    if (!o->bad) fdg_df_align(o);
done:
    free(tok);
    fdg_df_free(m);
}

unsigned char *fdg_df_pack(const unsigned char *d, size_t n, int level, size_t head, size_t tail, size_t *len) {
    fdg_df_buf o = { 0 };
    fdg_df_room(&o, head + tail + n / 8 + 64);
    o.n = head;
    if (!o.bad) fdg_df_all(&o, d, n, level);
    fdg_df_room(&o, tail);
    if (o.bad) return 0;
    *len = o.n + tail;
    return o.p;
}
