// PNG files for the standard module `image` (std/image.c): RGBA, 8 bits, and a deflate made for pixels. Filters turn
// smooth areas into small numbers and flat ones into runs of one byte, so on photos each block of about 128 KB gets
// its own Huffman code for bytes, runs become matches at distance 1, and no other matches are looked for. Pictures
// with repeated parts (text, user interfaces, tiles) need real matches: short trials on the picture itself decide
// (fdg_png_write). Sizes and times by kind of picture: bench/modules/README.md, image.
// Part of the runtime library only. Little-endian machines only, as all that Fledge runs on.
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint8_t *p; size_t n, cap; uint64_t bits; int nb; int bad; } fdg_png_out;

static void fdg_png_room(fdg_png_out *o, size_t more) {
    if (o->n + more <= o->cap) return;
    size_t cap = o->cap ? o->cap : 65536;
    while (cap < o->n + more) cap *= 2;
    uint8_t *p = realloc(o->p, cap);
    if (!p) { o->bad = 1; o->n = 0; return; }
    o->p = p; o->cap = cap;
}
static void fdg_png_bytes(fdg_png_out *o, const void *d, size_t n) {
    fdg_png_room(o, n);
    if (o->bad) return;
    memcpy(o->p + o->n, d, n);
    o->n += n;
}
static void fdg_png_be32(fdg_png_out *o, uint32_t v) {
    uint8_t b[4] = { (uint8_t)(v >> 24), (uint8_t)(v >> 16), (uint8_t)(v >> 8), (uint8_t)v };
    fdg_png_bytes(o, b, 4);
}
// Bits, least significant first; at most 32 at a time. The caller makes room (fdg_png_room) beforehand.
static inline void fdg_png_put(fdg_png_out *o, uint32_t v, int n) {
    o->bits |= (uint64_t)v << o->nb;
    o->nb += n;
    if (o->nb >= 32) {
        uint32_t w = (uint32_t)o->bits;
        memcpy(o->p + o->n, &w, 4);  // little-endian machines only (all that Fledge runs on)
        o->n += 4;
        o->bits >>= 32;
        o->nb -= 32;
    }
}
static void fdg_png_align(fdg_png_out *o) {
    fdg_png_room(o, 8);
    if (o->bad) { o->bits = 0; o->nb = 0; return; }
    while (o->nb > 0) {
        o->p[o->n++] = (uint8_t)o->bits;
        o->bits >>= 8;
        o->nb -= 8;
    }
    o->bits = 0;
    o->nb = 0;
}

// Code lengths of at most `limit` bits for n symbols with these counts (0: unused), as in zlib: a Huffman tree,
// then the overflow moved down when it is too deep.
static void fdg_png_lengths(const uint32_t *count, int n, int limit, uint8_t *len) {
    int sym[320], m = 0;
    uint32_t w[640];
    int parent[640];
    memset(len, 0, (size_t)n);
    for (int i = 0; i < n; i++) if (count[i]) sym[m++] = i;
    if (m == 0) return;
    if (m == 1) { len[sym[0]] = 1; return; }
    // sort the used symbols by count (insertion sort: at most 286 of them)
    for (int i = 1; i < m; i++) {
        int s = sym[i], j = i;
        while (j > 0 && count[sym[j - 1]] > count[s]) { sym[j] = sym[j - 1]; j--; }
        sym[j] = s;
    }
    // two queues: leaves in order, then inner nodes in the order made
    for (int i = 0; i < m; i++) w[i] = count[sym[i]];
    int leaf = 0, inner = m, made = m;
    for (int k = 0; k < m - 1; k++) {
        int pick[2];
        for (int t = 0; t < 2; t++) {
            if (leaf < m && (inner >= made || w[leaf] <= w[inner])) pick[t] = leaf++;
            else pick[t] = inner++;
        }
        w[made] = w[pick[0]] + w[pick[1]];
        parent[pick[0]] = parent[pick[1]] = made;
        made++;
    }
    // depths: the root is the last node
    int depth[640];
    depth[made - 1] = 0;
    for (int i = made - 2; i >= 0; i--) depth[i] = depth[parent[i]] + 1;
    int bl[64] = { 0 };
    for (int i = 0; i < m; i++) bl[depth[i] > limit ? limit : depth[i]]++;
    // make the lengths fit: the Kraft sum must stay 1 (zlib's gen_bitlen)
    uint32_t total = 0;
    for (int b = limit; b > 0; b--) total += (uint32_t)bl[b] << (limit - b);
    while (total > (1u << limit)) {
        bl[limit]--;
        for (int b = limit - 1; b > 0; b--) {
            if (bl[b]) { bl[b]--; bl[b + 1] += 2; break; }
        }
        total = 0;
        for (int b = limit; b > 0; b--) total += (uint32_t)bl[b] << (limit - b);
    }
    // the rarest symbols get the longest codes
    int i = 0;
    for (int b = limit; b > 0; b--)
        for (int k = 0; k < bl[b]; k++) len[sym[i++]] = (uint8_t)b;
}

// Canonical codes, bit-reversed for writing least significant bit first.
static void fdg_png_codes(const uint8_t *len, int n, uint16_t *code) {
    int bl[16] = { 0 }, next[16];
    for (int i = 0; i < n; i++) bl[len[i]]++;
    bl[0] = 0;
    int c = 0;
    for (int b = 1; b < 16; b++) { c = (c + bl[b - 1]) << 1; next[b] = c; }
    for (int i = 0; i < n; i++) {
        if (!len[i]) continue;
        unsigned v = (unsigned)next[len[i]]++, r = 0;
        for (int b = 0; b < len[i]; b++) { r = (r << 1) | (v & 1); v >>= 1; }
        code[i] = (uint16_t)r;
    }
}

static const uint16_t fdg_png_lbase[29] = { 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258 };
static const uint8_t fdg_png_lextra[29] = { 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0 };

// A token: a byte (< 256) or a run: 256 + its length (3 to 258), always at distance 1.
#define FDG_PNG_MINRUN 6

// The tokens of d[0..n) with runs only, their number, and how often each code of the length alphabet is used.
static size_t fdg_png_scan(const uint8_t *d, size_t n, uint16_t *tok, const uint8_t *lsym, uint32_t *count) {
    size_t t = 0, i = 0;
    memset(count, 0, 286 * sizeof *count);
    // A run: the byte before i and the next FDG_PNG_MINRUN at i all the same. Pairs of neighbours are compared
    // 16 at a time: f has 0x80 in byte j when d[i - 1 + j] == d[i + j] (j < 8), g the same for j = 8 to 15.
    // Most of the time no run starts in the next 8 bytes, and they go out as literals together.
    const uint64_t lo7 = 0x7F7F7F7F7F7F7F7Full;
    uint32_t c2[256] = { 0 }, c3[256] = { 0 }, c4[256] = { 0 };
    if (n > 0) { tok[t++] = d[0]; count[d[0]]++; i = 1; }
    while (i + 16 <= n) {
        uint64_t a0, b0, a1, b1;
        memcpy(&a0, d + i - 1, 8); memcpy(&b0, d + i, 8);
        memcpy(&a1, d + i + 7, 8); memcpy(&b1, d + i + 8, 8);
        uint64_t x = a0 ^ b0, y = a1 ^ b1;
        uint64_t f = ~(((x & lo7) + lo7) | x | lo7), g = ~(((y & lo7) + lo7) | y | lo7);
        uint64_t r = f & (f >> 8 | g << 56) & (f >> 16 | g << 48) & (f >> 24 | g << 40) & (f >> 32 | g << 32) & (f >> 40 | g << 24);
        if (!r) {
            for (int j = 0; j < 8; j++) tok[t + j] = d[i + j];
            for (int j = 0; j < 8; j += 4) { count[d[i + j]]++; c2[d[i + j + 1]]++; c3[d[i + j + 2]]++; c4[d[i + j + 3]]++; }
            t += 8; i += 8;
            continue;
        }
        size_t at = i + (size_t)(__builtin_ctzll(r) >> 3);
        for (; i < at; i++) { tok[t++] = d[i]; count[d[i]]++; }
        uint8_t c = d[i - 1];
        size_t k = FDG_PNG_MINRUN;
        while (k < 258 && i + k < n && d[i + k] == c) k++;
        tok[t++] = (uint16_t)(256 + k);
        count[257 + lsym[k]]++;
        i += k;
    }
    for (; i + FDG_PNG_MINRUN <= n; i++) {
        uint8_t c = d[i - 1];
        size_t k = 0;
        while (k < 258 && i + k < n && d[i + k] == c) k++;
        if (k >= FDG_PNG_MINRUN) {
            tok[t++] = (uint16_t)(256 + k);
            count[257 + lsym[k]]++;
            i += k - 1;
        } else {
            tok[t++] = d[i];
            count[d[i]]++;
        }
    }
    for (; i < n; i++) { tok[t++] = d[i]; count[d[i]]++; }
    for (int v = 0; v < 256; v++) count[v] += c2[v] + c3[v] + c4[v];
    count[256] = 1;
    return t;
}

// The codes of a block: code lengths and codes of both alphabets, made from the counts; returns the size of the
// block's body in bits, without the extra bits of lengths and distances.
typedef struct { uint8_t len[286], dlen[30]; uint16_t code[286], dcode[30]; } fdg_png_codeset;
static uint64_t fdg_png_codeset_make(fdg_png_codeset *c, const uint32_t *count, const uint32_t *dcount) {
    fdg_png_lengths(count, 286, 13, c->len);  // 13 bits at most: three tokens fit in the 57 bits free
    fdg_png_lengths(dcount, 30, 13, c->dlen);
    fdg_png_codes(c->len, 286, c->code);
    fdg_png_codes(c->dlen, 30, c->dcode);
    uint64_t bits = 0;
    for (int k = 0; k < 286; k++) bits += (uint64_t)count[k] * c->len[k];
    for (int k = 0; k < 30; k++) bits += (uint64_t)dcount[k] * c->dlen[k];
    return bits;
}
// The head of a block with its own codes; `more`: room for its body, made here as well.
static void fdg_png_head_out(fdg_png_out *o, const fdg_png_codeset *c, int last, size_t more) {
    int hlit = 286, hdist = 30;
    while (hlit > 257 && !c->len[hlit - 1]) hlit--;
    while (hdist > 1 && !c->dlen[hdist - 1]) hdist--;
    // the code lengths of both alphabets in one sequence, run-length coded with 16, 17, 18
    uint8_t all[316], cl[320], cx[320];
    memcpy(all, c->len, (size_t)hlit);
    memcpy(all + hlit, c->dlen, (size_t)hdist);
    int nall = hlit + hdist, ncl = 0;
    uint32_t ccount[19] = { 0 };
    for (int a = 0; a < nall;) {
        int v = all[a], r = 1;
        while (a + r < nall && all[a + r] == v) r++;
        if (v == 0 && r >= 3) {
            int k = r > 138 ? 138 : r;
            if (k >= 11) { cl[ncl] = 18; cx[ncl++] = (uint8_t)(k - 11); }
            else { cl[ncl] = 17; cx[ncl++] = (uint8_t)(k - 3); }
            ccount[cl[ncl - 1]]++;
            a += k;
        } else if (v != 0 && r >= 4) {
            cl[ncl] = (uint8_t)v; cx[ncl++] = 0; ccount[v]++;
            int k = r - 1 > 6 ? 6 : r - 1;
            cl[ncl] = 16; cx[ncl++] = (uint8_t)(k - 3); ccount[16]++;
            a += 1 + k;
        } else {
            cl[ncl] = (uint8_t)v; cx[ncl++] = 0; ccount[v]++;
            a++;
        }
    }
    uint8_t clen[19];
    uint16_t ccode[19];
    fdg_png_lengths(ccount, 19, 7, clen);
    fdg_png_codes(clen, 19, ccode);
    static const uint8_t order[19] = { 16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15 };
    int hclen = 19;
    while (hclen > 4 && !clen[order[hclen - 1]]) hclen--;
    fdg_png_room(o, 1024 + more);
    if (o->bad) return;
    fdg_png_put(o, (uint32_t)(last ? 1 : 0) | 2u << 1, 3);
    fdg_png_put(o, (uint32_t)(hlit - 257), 5);
    fdg_png_put(o, (uint32_t)(hdist - 1), 5);
    fdg_png_put(o, (uint32_t)(hclen - 4), 4);
    for (int k = 0; k < hclen; k++) fdg_png_put(o, clen[order[k]], 3);
    for (int k = 0; k < ncl; k++) {
        fdg_png_put(o, ccode[cl[k]], clen[cl[k]]);
        if (cl[k] == 16) fdg_png_put(o, cx[k], 2);
        else if (cl[k] == 17) fdg_png_put(o, cx[k], 3);
        else if (cl[k] == 18) fdg_png_put(o, cx[k], 7);
    }
}

// Writes the tokens of fdg_png_scan.
static void fdg_png_block(fdg_png_out *o, const uint16_t *tok, size_t t, const fdg_png_codeset *c, int last, const uint8_t *lsym) {
    const uint8_t *len = c->len;
    const uint16_t *code = c->code;
    fdg_png_head_out(o, c, last, t * 3);
    if (o->bad) return;
    // the distance code (0, for distance 1) has length 1 and code 0, written after the extra bits of a length
    uint32_t tab[256 + 259];
    for (int v = 0; v < 256; v++) tab[v] = (uint32_t)code[v] | (uint32_t)len[v] << 24;
    for (int r = 3; r <= 258; r++) {
        int sy = lsym[r], e = fdg_png_lextra[sy];
        tab[256 + r] = ((uint32_t)code[257 + sy] | (uint32_t)(r - fdg_png_lbase[sy]) << len[257 + sy]) | (uint32_t)(len[257 + sy] + e + 1) << 24;
    }
    // Three tokens at a time (at most 3 x 19 bits), then 8 bytes stored and the whole bytes kept: no branch.
    // The bits stay in locals: through o they would be stored and loaded again for every byte written.
    uint64_t bits = o->bits;
    int nb = o->nb;
    uint8_t *w = o->p + o->n;
    memcpy(w, &bits, 8);  // whole bytes out first: then at most 7 bits wait
    w += nb >> 3;
    bits >>= nb & ~7;
    nb &= 7;
    size_t k = 0;
    for (; k + 3 <= t; k += 3) {
        uint32_t e1 = tab[tok[k]], e2 = tab[tok[k + 1]], e3 = tab[tok[k + 2]];
        int l1 = (int)(e1 >> 24), l2 = (int)(e2 >> 24);
        bits |= ((uint64_t)(e1 & 0xFFFFFF) | (uint64_t)(e2 & 0xFFFFFF) << l1 | (uint64_t)(e3 & 0xFFFFFF) << (l1 + l2)) << nb;
        nb += l1 + l2 + (int)(e3 >> 24);
        memcpy(w, &bits, 8);
        w += nb >> 3;
        bits >>= nb & ~7;
        nb &= 7;
    }
    for (; k < t; k++) {
        uint32_t e = tab[tok[k]];
        bits |= (uint64_t)(e & 0xFFFFFF) << nb;
        nb += (int)(e >> 24);
        memcpy(w, &bits, 8);
        w += nb >> 3;
        bits >>= nb & ~7;
        nb &= 7;
    }
    o->n = (size_t)(w - o->p);
    o->bits = bits;
    o->nb = nb;
    fdg_png_put(o, code[256], len[256]);
}

/* ---- matches ----
   Pictures with repeated patterns (user interfaces, text, tiles, dithering) need real matches. Repeated parts
   mostly repeat as whole pixels, so one search looks only at the start of each pixel, with a hash of 6 bytes; the
   other looks at every byte, with a hash of 4, for smooth pictures whose filtered rows repeat. A table holds the
   last two places of each hash; after many misses the search takes larger steps. Whether matches pay is
   measured, not guessed: see fdg_png_write. */
#define FDG_PNG_WINDOW 32768
static const uint16_t fdg_png_dbase[30] = { 1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577 };
static inline int fdg_png_dsym(uint32_t d) {
    if (d <= 4) return (int)d - 1;
    int b = 31 - __builtin_clz(d - 1);
    return 2 * b + (int)((d - 1) >> (b - 1) & 1);
}
static inline uint32_t fdg_png_r32(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
static inline size_t fdg_png_same(const uint8_t *a, const uint8_t *b, size_t max) {
    size_t k = 0;
    while (k + 8 <= max) {
        uint64_t x, y;
        memcpy(&x, a + k, 8); memcpy(&y, b + k, 8);
        if (x != y) return k + (size_t)(__builtin_ctzll(x ^ y) >> 3);
        k += 8;
    }
    while (k < max && a[k] == b[k]) k++;
    return k;
}
// what a match is worth: about 4 bits a byte, less its distance
static inline int fdg_png_score(size_t k, uint32_t dist) { return (int)(k > 4096 ? 4096 : k) * 4 - (32 - __builtin_clz(dist)); }
// the two places of the hash of the bytes at p (8 can be read)
static inline uint32_t *fdg_png_slot(uint32_t *tab, int hbits, const uint8_t *p, int step) {
    uint64_t v;
    memcpy(&v, p, 8);
    return tab + (size_t)2 * (size_t)((v << (step == 1 ? 32 : 16)) * 0x9E3779B185EBCA87ull >> (64 - hbits));
}
// The best match at d[i], its length (0: none) and distance; remembers the place.
static inline size_t fdg_png_find(const uint8_t *d, size_t i, size_t n, size_t row, size_t back, uint32_t pos, uint32_t *tab, int hbits, int step, uint32_t *dist) {
    uint32_t *slot = fdg_png_slot(tab, hbits, d + i, step), at = pos + (uint32_t)i, v = fdg_png_r32(d + i);
    uint32_t dists[4] = { at - slot[0], at - slot[1], (uint32_t)row, 1 };
    slot[1] = slot[0];
    slot[0] = at;
    int best = 7;
    size_t len = 0;
    for (int c = 0; c < (step == 1 ? 4 : 3) && len < 64; c++) {
        uint32_t f = dists[c];
        if (f - 1 >= FDG_PNG_WINDOW || f > back + i || fdg_png_r32(d + i - f) != v) continue;
        size_t k = 4 + fdg_png_same(d + i + 4, d + i + 4 - f, n - i - 4);
        int s = fdg_png_score(k, f);
        if (s > best) { best = s; len = k; *dist = f; }
    }
    return len;
}
typedef struct { uint32_t count[286], dcount[30]; uint64_t extra; size_t t; } fdg_png_tokens;  // extra: the extra bits of all matches
/* The tokens of d[0..n), rows of `row` bytes that start with a filter byte: a byte, or length << 16 | distance.
   `back` bytes before d may be used; pos is the place of d in the whole stream, plus the window, so that the
   zeros of an empty table are too far away. step: 3 or 4 looks at pixels of so many bytes, 1 at bytes. Stops after `looks` searches;
   returns the bytes done. */
static inline __attribute__((always_inline)) size_t fdg_png_lz_step(const uint8_t *d, size_t n, size_t row, size_t back, uint32_t pos, uint32_t *tab, int hbits, const int step, int64_t looks, uint32_t *tok, const uint8_t *lsym, fdg_png_tokens *r) {
    size_t t = 0, lit = 0, i = 1, next = row;  // lit: bytes before it are in tokens; next: start of the next row
    uint32_t miss = 0;
    memset(r, 0, sizeof *r);
    while (i + 12 <= n) {
        if (looks-- <= 0) { n = i; break; }
        uint32_t dist = 0;
        size_t k = fdg_png_find(d, i, n, row, back, pos, tab, hbits, step, &dist);
        if (!k) {
            i += (size_t)step * (1 + (miss++ >> (step == 1 ? 7 : 5)));
            if (step > 1 && i >= next) { while (i >= next + row) next += row; i = next + 1; next += row; }
            continue;
        }
        if (step == 1 && k < 32) {  // a better match one byte later?
            uint32_t dist2 = 0;
            size_t k2 = fdg_png_find(d, i + 1, n, row, back, pos, tab, hbits, step, &dist2);
            if (k2 && fdg_png_score(k2, dist2) > fdg_png_score(k, dist) + 4) { i++; k = k2; dist = dist2; }
        }
        size_t s = i;
        while (s > lit && s + back > dist && d[s - 1] == *(d + s - 1 - dist)) { s--; k++; }
        for (; lit < s; lit++) { tok[t++] = d[lit]; r->count[d[lit]]++; }
        lit = s + k;
        for (size_t by = step == 1 ? 4 : step, q = i + by; q < lit && q < i + 64 && q + 8 <= n; q += by) {
            uint32_t *slot = fdg_png_slot(tab, hbits, d + q, step);
            slot[1] = slot[0];
            slot[0] = pos + (uint32_t)q;
        }
        int ds = fdg_png_dsym(dist);
        while (k) {
            size_t m = k > 258 ? (k - 258 < 3 ? k - 3 : 258) : k;
            tok[t++] = (uint32_t)m << 16 | (dist & 0xFFFF);
            r->count[257 + lsym[m]]++;
            r->dcount[ds]++;
            r->extra += fdg_png_lextra[lsym[m]] + (ds < 4 ? 0u : (unsigned)(ds - 2) >> 1);
            k -= m;
        }
        miss = 0;
        i = lit;
        if (step > 1) {  // to the start of the next pixel
            while (i >= next) next += row;
            size_t in = i - (next - row);
            i = in == 0 ? i + 1 : i + (size_t)(step - 1) - (in + (size_t)step - 2) % (size_t)step;
            if (i >= next) { i = next + 1; next += row; }
        }
    }
    for (; lit < n; lit++) { tok[t++] = d[lit]; r->count[d[lit]]++; }
    r->count[256] = 1;
    r->t = t;
    int any = 0;
    for (int v = 0; v < 30; v++) any |= r->dcount[v] != 0;
    if (!any) r->dcount[0] = 1;  // zlib wants a distance code
    return n;
}
static size_t fdg_png_lz(const uint8_t *d, size_t n, size_t row, size_t back, uint32_t pos, uint32_t *tab, int hbits, int step, int64_t looks, uint32_t *tok, const uint8_t *lsym, fdg_png_tokens *r) {
    if (step == 1) return fdg_png_lz_step(d, n, row, back, pos, tab, hbits, 1, looks, tok, lsym, r);
    return step == 3 ? fdg_png_lz_step(d, n, row, back, pos, tab, hbits, 3, looks, tok, lsym, r) : fdg_png_lz_step(d, n, row, back, pos, tab, hbits, 4, looks, tok, lsym, r);
}
// The same with runs only: 16-bit tokens (fdg_png_scan), and the bit of each distance counted as extra.
static void fdg_png_runs(const uint8_t *d, size_t n, uint16_t *tok, const uint8_t *lsym, fdg_png_tokens *r) {
    memset(r, 0, sizeof *r);
    r->t = fdg_png_scan(d, n, tok, lsym, r->count);
    r->dcount[0] = 1;  // zlib wants one code at least, of one bit
    for (int s = 0; s < 29; s++) r->extra += (uint64_t)r->count[257 + s] * (1u + fdg_png_lextra[s]);
}

static void fdg_png_block_lz(fdg_png_out *o, const uint32_t *tok, size_t t, const fdg_png_codeset *c, int last, const uint8_t *lsym) {
    fdg_png_head_out(o, c, last, t * 6);  // a match takes at most 13 + 5 + 13 + 13 bits
    if (o->bad) return;
    uint64_t bits = o->bits;
    int nb = o->nb;
    uint8_t *w = o->p + o->n;
#define FDG_PNG_FLUSH memcpy(w, &bits, 8); w += nb >> 3; bits >>= nb & ~7; nb &= 7;
    FDG_PNG_FLUSH
    for (size_t k = 0; k < t; k++) {
        uint32_t e = tok[k];
        if (e < 256) {
            bits |= (uint64_t)c->code[e] << nb; nb += c->len[e];
            if (k + 1 < t && tok[k + 1] < 256) { e = tok[++k]; bits |= (uint64_t)c->code[e] << nb; nb += c->len[e]; }
        } else {
            uint32_t m = e >> 16, dist = ((e - 1) & 0xFFFF) + 1;
            int sy = lsym[m], ds = fdg_png_dsym(dist), dx = ds < 4 ? 0 : (ds - 2) >> 1;
            bits |= (uint64_t)c->code[257 + sy] << nb; nb += c->len[257 + sy];
            bits |= (uint64_t)(m - fdg_png_lbase[sy]) << nb; nb += fdg_png_lextra[sy];
            bits |= (uint64_t)c->dcode[ds] << nb; nb += c->dlen[ds];
            bits |= (uint64_t)(dist - fdg_png_dbase[ds]) << nb; nb += dx;
        }
        FDG_PNG_FLUSH
    }
#undef FDG_PNG_FLUSH
    o->n = (size_t)(w - o->p);
    o->bits = bits;
    o->nb = nb;
    fdg_png_put(o, c->code[256], c->len[256]);
}

// Adler-32 of zlib, 16 bytes at a time: va sums the bytes of each lane, vb the sums before each step
static uint32_t fdg_png_adler(uint32_t a, const uint8_t *p, size_t n) {
    uint32_t s1 = a & 0xffff, s2 = a >> 16;
    while (n >= 16) {
        size_t k = n < 5536 ? n & ~(size_t)15 : 5536;
        n -= k;
        uint32_t va[16] = { 0 }, vb[16] = { 0 };
        for (size_t i = 0; i < k; i += 16, p += 16)
            for (int j = 0; j < 16; j++) { vb[j] += va[j]; va[j] += p[j]; }
        uint64_t sa = 0, sb = 0, sw = 0;
        for (int j = 0; j < 16; j++) { sa += va[j]; sb += vb[j]; sw += (uint64_t)(16 - j) * va[j]; }
        s2 = (uint32_t)((s2 + (uint64_t)k * s1 + 16 * sb + sw) % 65521);
        s1 = (uint32_t)((s1 + sa) % 65521);
    }
    while (n--) { s1 += *p++; s2 += s1; }
    return (s2 % 65521) << 16 | (s1 % 65521);
}

#if defined(__ARM_FEATURE_CRC32)
#include <arm_acle.h>
// the CRC instructions of ARMv8 compute the CRC-32 of PNG (and zlib)
static uint32_t fdg_png_crc(uint32_t c, const uint8_t *p, size_t n) {
    c = ~c;
    for (; n >= 8; n -= 8, p += 8) {
        uint64_t v;
        memcpy(&v, p, 8);
        c = __crc32d(c, v);
    }
    while (n--) c = __crc32b(c, *p++);
    return ~c;
}
#else
static uint32_t fdg_png_crc_table[8][256];
static int fdg_png_crc_ready;
static uint32_t fdg_png_crc(uint32_t c, const uint8_t *p, size_t n) {
    // slicing by 8; the table is made on first use (two threads making it at once write the same values)
    if (!__atomic_load_n(&fdg_png_crc_ready, __ATOMIC_ACQUIRE)) {
        for (uint32_t i = 0; i < 256; i++) {
            uint32_t v = i;
            for (int k = 0; k < 8; k++) v = v & 1 ? 0xedb88320u ^ (v >> 1) : v >> 1;
            fdg_png_crc_table[0][i] = v;
        }
        for (int t = 1; t < 8; t++)
            for (int i = 0; i < 256; i++) fdg_png_crc_table[t][i] = (fdg_png_crc_table[t - 1][i] >> 8) ^ fdg_png_crc_table[0][fdg_png_crc_table[t - 1][i] & 255];
        __atomic_store_n(&fdg_png_crc_ready, 1, __ATOMIC_RELEASE);
    }
    c = ~c;
    while (n >= 8) {
        uint32_t a, b;
        memcpy(&a, p, 4); memcpy(&b, p + 4, 4);
        a ^= c;
        c = fdg_png_crc_table[7][a & 255] ^ fdg_png_crc_table[6][a >> 8 & 255] ^ fdg_png_crc_table[5][a >> 16 & 255] ^ fdg_png_crc_table[4][a >> 24]
            ^ fdg_png_crc_table[3][b & 255] ^ fdg_png_crc_table[2][b >> 8 & 255] ^ fdg_png_crc_table[1][b >> 16 & 255] ^ fdg_png_crc_table[0][b >> 24];
        p += 8; n -= 8;
    }
    while (n--) c = fdg_png_crc_table[0][(c ^ *p++) & 255] ^ (c >> 8);
    return ~c;
}
#endif


static void fdg_png_chunk(fdg_png_out *o, const char *type, const uint8_t *d, size_t n) {
    fdg_png_be32(o, (uint32_t)n);
    size_t at = o->n;
    fdg_png_bytes(o, type, 4);
    if (n) fdg_png_bytes(o, d, n);
    if (o->bad) return;
    fdg_png_be32(o, fdg_png_crc(0, o->p + at, n + 4));
}

// Filters one row of n bytes (bpp per pixel) with filter f into out; prev: the row above (zeros for the first).
// Returns the sum of the filtered bytes read as signed, without sign: the smaller, the better they compress.
// The sums run in 32 bits (vector lanes of 64 bits would be slow), 16 MB at a time so that they cannot overflow.
static inline int16_t fdg_png_paeth(int16_t a, int16_t b, int16_t c) {
    int16_t pa = (int16_t)(b - c), pb = (int16_t)(a - c), pc = (int16_t)(pa + pb);
    pa = pa < 0 ? (int16_t)-pa : pa;  // abs() would widen the lanes to 32 bits
    pb = pb < 0 ? (int16_t)-pb : pb;
    pc = pc < 0 ? (int16_t)-pc : pc;
    int16_t bc = pb <= pc ? b : c;
    return (pa <= pb) & (pa <= pc) ? a : bc;
}
#define FDG_PNG_ROW(from, value) \
    for (size_t e, i0 = (from); i0 < n; i0 = e) { \
        e = n - i0 > (1u << 24) ? i0 + (1u << 24) : n; \
        uint32_t sum = 0; \
        for (size_t i = i0; i < e; i++) { uint8_t v = (uint8_t)(value); out[i] = v; sum += (uint32_t)abs((int8_t)v); } \
        s += sum; \
    }
static uint64_t fdg_png_filter(int f, const uint8_t *x, const uint8_t *prev, size_t n, size_t bpp, uint8_t *out) {
    uint64_t s = 0;
    size_t m = n < bpp ? n : bpp;  // the first pixel has none to its left
    switch (f) {
    case 0: FDG_PNG_ROW(0, x[i]) break;
    case 1:
        for (size_t i = 0; i < m; i++) { out[i] = x[i]; s += (uint32_t)abs((int8_t)x[i]); }
        FDG_PNG_ROW(bpp, x[i] - x[i - bpp])
        break;
    case 2: FDG_PNG_ROW(0, x[i] - prev[i]) break;
    case 3:
        for (size_t i = 0; i < m; i++) { out[i] = (uint8_t)(x[i] - (prev[i] >> 1)); s += (uint32_t)abs((int8_t)out[i]); }
        FDG_PNG_ROW(bpp, x[i] - ((x[i - bpp] + prev[i]) >> 1))
        break;
    default:
        for (size_t i = 0; i < m; i++) { out[i] = (uint8_t)(x[i] - prev[i]); s += (uint32_t)abs((int8_t)out[i]); }
        // Paeth without branches, so that the compiler can use vectors; 16-bit lanes hold every difference
        FDG_PNG_ROW(bpp, x[i] - fdg_png_paeth(x[i - bpp], prev[i], prev[i - bpp]))
        break;
    }
    return s;
}

// About how many bits a block with these tokens takes: its entropy and its extra bits, without its head.
static double fdg_png_bits(const fdg_png_tokens *r) {
    double bits = (double)r->extra;
    for (int a = 0; a < 2; a++) {
        const uint32_t *count = a ? r->dcount : r->count;
        int n = a ? 30 : 286;
        double all = 0;
        for (int k = 0; k < n; k++) all += count[k];
        for (int k = 0; k < n; k++) if (count[k]) bits += count[k] * log2(all / count[k]);
    }
    return bits;
}

// The rows of a group, `rows` of them from x on, the one above at prev: filtered into d, each with the filter that
// leaves the smallest numbers (sum of absolute values, as signed bytes).
static void fdg_png_rows(const uint8_t *x, const uint8_t *prev, size_t row, size_t bpp, int rows, uint8_t *tmp, uint8_t *d) {
    for (; rows > 0; rows--, prev = x, x += row, d += row + 1) {
        int best = 0;
        uint64_t bestc = UINT64_MAX;
        for (int k = 0; k < 5; k++) {
            uint64_t c = fdg_png_filter(k, x, prev, row, bpp, tmp + row * (size_t)k);
            if (c < bestc) { bestc = c; best = k; }
        }
        d[0] = (uint8_t)best;
        memcpy(d + 1, tmp + row * (size_t)best, row);
    }
}
static void fdg_png_raw(const uint8_t *x, size_t row, int rows, uint8_t *d) {
    for (; rows > 0; rows--, x += row, d += row + 1) { d[0] = 0; memcpy(d + 1, x, row); }
}
// whether all n pixels have alpha 255
static int fdg_png_opaque(const uint8_t *px, size_t n) {
    while (n) {
        size_t k = n < 4096 ? n : 4096;
        uint8_t a = 255;
        for (size_t i = 0; i < k; i++) a &= px[i * 4 + 3];
        if (a != 255) return 0;
        px += k * 4; n -= k;
    }
    return 1;
}
// n RGBA pixels as RGB; one byte after them is written too
static void fdg_png_rgb(const uint8_t *px, size_t n, uint8_t *to) {
    for (size_t i = 0; i < n; i++) memcpy(to + i * 3, px + i * 4, 4);
}

/* A PNG file of w x h RGBA pixels into o (o->bad on failure). Rows are filtered and compressed a group at a
   time, each group a deflate block of about 128 KB, so that no filtered copy of the whole image is made.
   Pictures without transparency are written without alpha, as RGB: smaller, and fewer bytes to compress.
   There are four ways to code a group: filtered rows with runs only, with matches of pixels or with matches of
   bytes, and rows as they are with matches of pixels. Matches make pictures with repeated parts much smaller,
   and cost time for nothing on photos. So:
   - The start of a group is tried in all ways (so many searches each), and the best is kept until the next
     trial: after FDG_PNG_TRIAL groups, or when the groups get half as large again (other content). While runs
     stay the best way, as on photos, trials get rarer.
   - Matches are slower than runs, and of bytes the slowest, so they must save enough (fdg_png_worth).
   - Groups with matches are compared with the same group with runs, and the smaller one is written. When
     matches save less than 1/24, the next groups use runs. */
#define FDG_PNG_TRIAL 16
enum { FDG_PNG_RUNS, FDG_PNG_PIXELS, FDG_PNG_RAW, FDG_PNG_BYTES };
static const int fdg_png_looks[4] = { 0, 6000, 3000, 2000 };  // searches in a trial
static const double fdg_png_worth[4] = { 1, 0.96, 0.96, 0.75 };  // size over that of the best way before it
static int fdg_png_trial(const uint8_t *df, const uint8_t *dr, size_t n, size_t row, int bpp, uint32_t pos, uint32_t *tab, int hbits, uint16_t *tok, uint32_t *lz, const uint8_t *lsym) {
    fdg_png_tokens r;
    int way = FDG_PNG_RUNS;
    double best = 1;  // size over that with runs
    for (int k = 1; k < 4; k++) {
        size_t part = fdg_png_lz(k == FDG_PNG_RAW ? dr : df, n, row, 0, pos, tab, hbits, k == FDG_PNG_BYTES ? 1 : bpp, fdg_png_looks[k], lz, lsym, &r);
        double cost = fdg_png_bits(&r);
        fdg_png_runs(df, part, tok, lsym, &r);
        cost /= fdg_png_bits(&r) + 1;
        if (cost < (k == FDG_PNG_RAW && way ? best : best * fdg_png_worth[k])) { best = cost; way = k; }
    }
    return way;
}
static void fdg_png_write(fdg_png_out *o, const uint8_t *px, int w, int h) {
    int opaque = fdg_png_opaque(px, (size_t)w * (size_t)h), bpp = opaque ? 3 : 4;
    size_t row = (size_t)w * (size_t)bpp, per = (1 << 17) / (row + 1);
    if (per < 1) per = 1;
    if (per > (size_t)h) per = (size_t)h;
    size_t group = (row + 1) * per;
    int hbits = 7;  // the table has room for two places of each of 1 << hbits hashes
    while (hbits < 14 && (size_t)1 << hbits < group / 8) hbits++;
    uint8_t *f = malloc(FDG_PNG_WINDOW + group), *raw = malloc(FDG_PNG_WINDOW + group), *zero = calloc(row, 1), *tmp = malloc(row * 5);
    uint8_t *rgb = opaque ? calloc(per + 1, row + 1) : 0;  // the row above the group, then its rows
    uint16_t *tok = malloc(group * sizeof *tok);
    uint32_t *lz = malloc(group * sizeof *lz), *tab = calloc((size_t)4 << hbits, sizeof *tab);  // the second half for trials
    if (!f || !raw || !zero || !tmp || !tok || !lz || !tab || (opaque && !rgb)) { o->bad = 1; goto done; }
    uint8_t lsym[259];
    for (int s = 0, r = 3; r <= 258; r++) {
        while (s < 28 && r >= fdg_png_lbase[s + 1]) s++;
        lsym[r] = (uint8_t)s;
    }
    static const uint8_t sig[8] = { 137, 'P', 'N', 'G', 13, 10, 26, 10 };
    fdg_png_bytes(o, sig, 8);
    uint8_t ihdr[13] = { (uint8_t)(w >> 24), (uint8_t)(w >> 16), (uint8_t)(w >> 8), (uint8_t)w, (uint8_t)(h >> 24), (uint8_t)(h >> 16), (uint8_t)(h >> 8), (uint8_t)h, 8, opaque ? 2 : 6, 0, 0, 0 };
    fdg_png_chunk(o, "IHDR", ihdr, 13);
    size_t at = o->n;  // the IDAT chunk: its length is set at the end
    fdg_png_bytes(o, "\0\0\0\0IDAT\x78\x01", 10);
    uint32_t adler = 1, pos = FDG_PNG_WINDOW + 1;
    int way = FDG_PNG_RUNS, left = 0, every = FDG_PNG_TRIAL / 2, g = 0, close = 0;  // left: groups until the next trial
    size_t back = 0;  // bytes before the group that matches may use
    uint64_t usual = 0;  // bits of a group
    for (int y0 = 0; y0 < h && !o->bad; y0 += (int)per, g++) {
        int y1 = y0 + (int)per < h ? y0 + (int)per : h, have_f = 0, have_raw = 0, next = -1;
        size_t n = (row + 1) * (size_t)(y1 - y0), t;
        uint8_t *df = f + FDG_PNG_WINDOW, *dr = raw + FDG_PNG_WINDOW, *d;
        fdg_png_tokens r;
        fdg_png_codeset cs;
        const uint8_t *x = px + (size_t)w * 4 * (size_t)y0, *prev = y0 ? x - row : zero;
        if (opaque) {
            if (y0) memcpy(rgb, rgb + row * per, row);
            fdg_png_rgb(x, (size_t)w * (size_t)(y1 - y0), rgb + row);
            x = rgb + row; prev = rgb;
        }
        for (int again = 0;; again = 1) {
            int trial = left <= 0 || again;
            if (trial) {
                if (!have_f) fdg_png_rows(x, prev, row, (size_t)bpp, y1 - y0, tmp, df);
                if (!have_raw) fdg_png_raw(x, row, y1 - y0, dr);
                have_f = have_raw = 1;
                int was = way;
                way = fdg_png_trial(df, dr, n, row + 1, bpp, pos, tab + ((size_t)2 << hbits), hbits, tok, lz, lsym);
                // only the buffer of the last way holds the bytes before this group
                if ((way == FDG_PNG_RAW) != (was == FDG_PNG_RAW)) back = 0;
                left = every = way != FDG_PNG_RUNS || again ? FDG_PNG_TRIAL : every < 128 ? every * 2 : 128;
                usual = 0;
            }
            if (way == FDG_PNG_RAW) { if (!have_raw) fdg_png_raw(x, row, y1 - y0, dr); have_raw = 1; d = dr; }
            else { if (!have_f) fdg_png_rows(x, prev, row, (size_t)bpp, y1 - y0, tmp, df); have_f = 1; d = df; }
            if (way == FDG_PNG_RUNS) fdg_png_runs(d, n, tok, lsym, &r);
            else fdg_png_lz(d, n, row + 1, back, pos, tab, hbits, way == FDG_PNG_BYTES ? 1 : bpp, INT64_MAX, lz, lsym, &r);
            t = r.t;
            uint64_t size = fdg_png_codeset_make(&cs, r.count, r.dcount) + r.extra;
            // the check takes time, also for filters when rows are coded as they are: while matches win clearly, at
            // every fourth group
            if (way != FDG_PNG_RUNS && (trial || close || g % 4 == 0)) {
                fdg_png_codeset cr;
                if (!have_f) fdg_png_rows(x, prev, row, (size_t)bpp, y1 - y0, tmp, df);
                have_f = 1;
                fdg_png_runs(df, n, tok, lsym, &r);
                uint64_t runs = fdg_png_codeset_make(&cr, r.count, r.dcount) + r.extra;
                close = size > runs / 4 * 3 && way != FDG_PNG_RAW;
                if (size > runs - runs / 24) { next = FDG_PNG_RUNS; left = FDG_PNG_TRIAL / 2; }
                if (size >= runs) {
                    if (way == FDG_PNG_RAW) back = 0;
                    way = FDG_PNG_RUNS; size = runs; t = r.t; cs = cr; d = df;
                }
            }
            size += 1 << 15;  // small groups count as alike
            if (usual && y1 < h && size > usual * 3 / 2) continue;  // once: usual is 0 then
            usual -= usual / 4;  // forgets slowly, so that blank rows between full ones do not count as new content
            if (size > usual) usual = size;
            break;
        }
        left--;
        adler = fdg_png_adler(adler, d, n);
        if (way == FDG_PNG_RUNS) fdg_png_block(o, tok, t, &cs, y1 == h, lsym);
        else fdg_png_block_lz(o, lz, t, &cs, y1 == h, lsym);
        // the last 32 KB stay before the next group
        size_t keep = back + n < FDG_PNG_WINDOW ? back + n : FDG_PNG_WINDOW;
        memmove(d - keep, d + n - keep, keep);
        back = keep;
        pos += (uint32_t)n;
        if (next >= 0) {
            if (way == FDG_PNG_RAW) back = 0;
            way = next;
        }
    }
    fdg_png_align(o);
    fdg_png_be32(o, adler);
    if (o->bad) goto done;
    size_t n = o->n - at - 8;
    uint8_t len[4] = { (uint8_t)(n >> 24), (uint8_t)(n >> 16), (uint8_t)(n >> 8), (uint8_t)n };
    memcpy(o->p + at, len, 4);
    fdg_png_be32(o, fdg_png_crc(0, o->p + at + 4, n + 4));
    fdg_png_chunk(o, "IEND", 0, 0);
done:
    free(f); free(raw); free(rgb); free(zero); free(tmp); free(tok); free(lz); free(tab);
}

/* The bytes of a PNG file of w x h RGBA pixels (malloc'd, *len of them), or NULL when memory runs out. */
unsigned char *fdg_png_encode(const unsigned char *px, int w, int h, int64_t *len) {
    fdg_png_out o = { 0 };
    if (w <= 0 || h <= 0) return 0;
    fdg_png_write(&o, px, w, h);
    if (o.bad) { free(o.p); return 0; }
    *len = (int64_t)o.n;
    return o.p;
}

/* ---- reading ----
   PNG files of 8-bit grey, grey with alpha, RGB, RGBA or palette pixels that are not interlaced (nearly all) are
   read here straight into RGBA pixels made by the caller. Without alpha, the image data is inflated all at once by
   libdeflate (std/lib/deflate.c) into the end of those pixels, where it fits, and each row is unfiltered and widened
   to RGBA in place from the start: the image data is the only copy. RGBA rows are as long as the pixels and fit
   nowhere: the file is read in pieces, inflated by the system's zlib a row at a time. Other files go to stb_image
   (std/lib/stb.c). */
#include <stdio.h>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#define fdg_png_dlopen(name) ((void *)LoadLibraryA(name))
#define fdg_png_dlsym(lib, name) ((void *)GetProcAddress((HMODULE)(lib), name))
#else
#include <dlfcn.h>
#define fdg_png_dlopen(name) dlopen(name, RTLD_NOW | RTLD_LOCAL)
#define fdg_png_dlsym(lib, name) dlsym(lib, name)
#endif

// zlib's z_stream; its layout is part of zlib's ABI
typedef struct {
    const uint8_t *next_in; unsigned avail_in; unsigned long total_in;
    uint8_t *next_out; unsigned avail_out; unsigned long total_out;
    const char *msg; void *state; void *zalloc, *zfree, *opaque;
    int data_type; unsigned long adler, reserved;
} fdg_png_zs;
typedef struct {
    int (*init)(fdg_png_zs *, const char *, int);
    int (*inflate)(fdg_png_zs *, int);
    int (*end)(fdg_png_zs *);
} fdg_png_zlib;
static fdg_png_zlib fdg_png_z;
static int fdg_png_z_state;  // 0 not tried, 1 there, 2 missing
static int fdg_png_zlib_ok(void) {
    int st = __atomic_load_n(&fdg_png_z_state, __ATOMIC_ACQUIRE);
    if (st) return st == 1;
    const char *names[] = { "libz.1.dylib", "/usr/lib/libz.1.dylib", "libz.so.1", "libz.so", "libz.dylib", "zlib1.dll" };
    fdg_png_zlib z = { 0 };
    for (size_t i = 0; i < sizeof names / sizeof *names; i++) {
        void *l = fdg_png_dlopen(names[i]);
        if (!l) continue;
        *(void **)&z.init = fdg_png_dlsym(l, "inflateInit_");
        *(void **)&z.inflate = fdg_png_dlsym(l, "inflate");
        *(void **)&z.end = fdg_png_dlsym(l, "inflateEnd");
        if (z.init && z.inflate && z.end) break;
        memset(&z, 0, sizeof z);
    }
    // two threads at once find the same functions
    if (z.init) fdg_png_z = z;
    __atomic_store_n(&fdg_png_z_state, z.init ? 1 : 2, __ATOMIC_RELEASE);
    return z.init != 0;
}

// bytes from a file or from memory
typedef struct { FILE *f; const uint8_t *m; size_t n, at; } fdg_png_src;
static size_t fdg_png_get(fdg_png_src *s, void *to, size_t n) {
    if (s->f) return fread(to, 1, n, s->f);
    size_t k = s->n - s->at < n ? s->n - s->at : n;
    memcpy(to, s->m + s->at, k);
    s->at += k;
    return k;
}
static uint32_t fdg_png_rd32(const uint8_t *b) { return (uint32_t)b[0] << 24 | (uint32_t)b[1] << 16 | (uint32_t)b[2] << 8 | b[3]; }

/* The size of a PNG file this reader takes: 1 and *w, *h after the signature and IHDR (33 bytes read), 0 when
   stb must read it. */
static int fdg_png_head(fdg_png_src *s, int *w, int *h, int *ctype) {
    uint8_t b[33];
    if (fdg_png_get(s, b, 33) != 33) return 0;
    static const uint8_t sig[8] = { 137, 'P', 'N', 'G', 13, 10, 26, 10 };
    if (memcmp(b, sig, 8) != 0 || fdg_png_rd32(b + 8) != 13 || memcmp(b + 12, "IHDR", 4) != 0) return 0;
    uint32_t x = fdg_png_rd32(b + 16), y = fdg_png_rd32(b + 20);
    int depth = b[24], ct = b[25], interlace = b[28];
    if (x == 0 || y == 0 || x > (1u << 24) || y > (1u << 24) || depth != 8 || interlace != 0 || b[26] != 0 || b[27] != 0) return 0;
    if (ct != 0 && ct != 2 && ct != 3 && ct != 4 && ct != 6) return 0;
    if (ct == 6 && !fdg_png_zlib_ok()) return 0;
    *w = (int)x; *h = (int)y; *ctype = ct;
    return 1;
}
int fdg_png_head_file(FILE *f, int *w, int *h, int *ctype) { fdg_png_src s = { f, 0, 0, 0 }; return fdg_png_head(&s, w, h, ctype); }
int fdg_png_head_memory(const uint8_t *m, size_t n, int *w, int *h, int *ctype) { fdg_png_src s = { 0, m, n, 0 }; return fdg_png_head(&s, w, h, ctype); }

// undoes filter f of one row of n bytes, bpp bytes a pixel: x the filtered bytes, out the row, prev the row above
static void fdg_png_unfilter(int f, const uint8_t *x, uint8_t *out, const uint8_t *prev, size_t n, int bpp) {
    size_t i = 0;
    switch (f) {
    case 0: memcpy(out, x, n); break;
    case 1:
        for (; i < (size_t)bpp && i < n; i++) out[i] = x[i];
        for (; i < n; i++) out[i] = (uint8_t)(x[i] + out[i - bpp]);
        break;
    case 2: for (; i < n; i++) out[i] = (uint8_t)(x[i] + prev[i]); break;
    case 3:
        for (; i < (size_t)bpp && i < n; i++) out[i] = (uint8_t)(x[i] + (prev[i] >> 1));
        for (; i < n; i++) out[i] = (uint8_t)(x[i] + ((out[i - bpp] + prev[i]) >> 1));
        break;
    default:
        for (; i < (size_t)bpp && i < n; i++) out[i] = (uint8_t)(x[i] + prev[i]);
        for (; i < n; i++) {
            int a = out[i - bpp], b = prev[i], c = prev[i - bpp];
            int pa = abs(b - c), pb = abs(a - c), pc = abs(a + b - 2 * c);
            out[i] = (uint8_t)(x[i] + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c));
        }
        break;
    }
}

/* Undoes filter f of one row of w RGBA pixels (bpp 4) or of RGB pixels (3), which become RGBA in the same step: x the
   filtered bytes, with one more that can be read, out the row, prev the row above, both RGBA. Each pixel needs the one
   before, so all its channels are done at once. */
typedef uint8_t fdg_png_u8 __attribute__((vector_size(8)));
typedef uint16_t fdg_png_u16 __attribute__((vector_size(16)));
typedef int16_t fdg_png_i16 __attribute__((vector_size(16)));
static inline fdg_png_u8 fdg_png_px(const uint8_t *p) {
    uint32_t v;
    memcpy(&v, p, 4);
    return (fdg_png_u8)(uint64_t)v;
}
static inline void fdg_png_px_out(uint8_t *p, fdg_png_u8 v, uint32_t alpha) {
    uint32_t q = (uint32_t)(uint64_t)v | alpha;
    memcpy(p, &q, 4);
}
static inline fdg_png_i16 fdg_png_wide(fdg_png_u8 v) { return __builtin_convertvector(v, fdg_png_i16); }
static inline fdg_png_i16 fdg_png_abs(fdg_png_i16 v) { fdg_png_i16 m = v >> 15; return (v ^ m) - m; }
static inline __attribute__((always_inline)) void fdg_png_unfilter_to4(int f, const uint8_t *x, uint8_t *out, const uint8_t *prev, int w, const int bpp) {
    fdg_png_u8 a = { 0 };
    const uint32_t alpha = bpp == 3 ? 0xFF000000u : 0;  // little-endian, like all systems of Fledge
    switch (f) {
    case 0:
        if (bpp == 4) memcpy(out, x, (size_t)w * 4);
        else for (int i = 0; i < w; i++) fdg_png_px_out(out + i * 4, fdg_png_px(x + i * bpp), alpha);
        break;
    case 1:
        for (int i = 0; i < w; i++) { a += fdg_png_px(x + i * bpp); fdg_png_px_out(out + i * 4, a, alpha); }
        break;
    case 2:
        for (int i = 0; i < w; i++) fdg_png_px_out(out + i * 4, fdg_png_px(x + i * bpp) + fdg_png_px(prev + i * 4), alpha);
        break;
    case 3:
        for (int i = 0; i < w; i++) {
            fdg_png_u8 b = fdg_png_px(prev + i * 4);
            a = fdg_png_px(x + i * bpp) + __builtin_convertvector((__builtin_convertvector(a, fdg_png_u16) + __builtin_convertvector(b, fdg_png_u16)) >> 1, fdg_png_u8);
            fdg_png_px_out(out + i * 4, a, alpha);
        }
        break;
    default: {
        fdg_png_i16 c = { 0 }, l = { 0 }, low = { 255, 255, 255, 255, 255, 255, 255, 255 };
        for (int i = 0; i < w; i++) {
            fdg_png_i16 b = fdg_png_wide(fdg_png_px(prev + i * 4)), da = b - c, db = l - c;
            fdg_png_i16 pa = fdg_png_abs(da), pb = fdg_png_abs(db), pc = fdg_png_abs(da + db);
            fdg_png_i16 usea = (pa <= pb) & (pa <= pc), useb = pb <= pc;
            fdg_png_i16 p = (l & usea) | (~usea & ((b & useb) | (c & ~useb)));
            l = (fdg_png_wide(fdg_png_px(x + i * bpp)) + p) & low;
            c = b;
            fdg_png_px_out(out + i * 4, __builtin_convertvector(l, fdg_png_u8), alpha);
        }
    }
    }
}

// one row cur of grey, grey and alpha, palette or RGB pixels with a colour key (tRNS), unfiltered, as RGBA into o
static void fdg_png_widen(int ct, const uint8_t *cur, uint8_t *o, int w, uint8_t (*pal)[4], int trns, const uint16_t *key) {
    if (ct == 2)
        for (int i = 0; i < w; i++) {
            o[i * 4] = cur[i * 3]; o[i * 4 + 1] = cur[i * 3 + 1]; o[i * 4 + 2] = cur[i * 3 + 2];
            o[i * 4 + 3] = trns && cur[i * 3] == key[0] && cur[i * 3 + 1] == key[1] && cur[i * 3 + 2] == key[2] ? 0 : 255;
        }
    else if (ct == 0)
        for (int i = 0; i < w; i++) { o[i * 4] = o[i * 4 + 1] = o[i * 4 + 2] = cur[i]; o[i * 4 + 3] = trns && cur[i] == key[0] ? 0 : 255; }
    else if (ct == 4)
        for (int i = 0; i < w; i++) { o[i * 4] = o[i * 4 + 1] = o[i * 4 + 2] = cur[i * 2]; o[i * 4 + 3] = cur[i * 2 + 1]; }
    else
        for (int i = 0; i < w; i++) memcpy(o + i * 4, pal[cur[i]], 4);
}

#if __has_include("libdeflate/libdeflate.h")
#include "libdeflate/libdeflate.h"
#elif !defined(FDG_LIBDEFLATE_DECL)
// of libdeflate.h (std/lib/deflate.c), for tests/asm, which compiles this file without vendor/
#define FDG_LIBDEFLATE_DECL
struct libdeflate_decompressor;
struct libdeflate_decompressor *libdeflate_alloc_decompressor(void);
void libdeflate_free_decompressor(struct libdeflate_decompressor *d);
enum libdeflate_result { LIBDEFLATE_SUCCESS = 0, LIBDEFLATE_BAD_DATA = 1, LIBDEFLATE_SHORT_OUTPUT = 2, LIBDEFLATE_INSUFFICIENT_SPACE = 3 };
enum libdeflate_result libdeflate_zlib_decompress(struct libdeflate_decompressor *d, const void *in, size_t in_n, void *out, size_t out_avail, size_t *actual_out);
#endif

/* The pixels after fdg_png_head into out (w x h RGBA), for pixels without an alpha channel (ct not 6): all image
   data, then libdeflate. Its rows (a filter byte and w * bpp bytes each, bpp at most 3) take at most 4 w bytes each,
   so they are inflated into the end of out. Row y is unfiltered into the start of row y of out: its bytes
   lie (h - y) (w - 1) + 1 bytes or more after it, so that pixel i is read before it is written over, and nothing of
   the rows below is. 1 when done, 0 with a reason in *why. */
static int fdg_png_body_whole(fdg_png_src *s, int w, int h, int ct, uint8_t *out, const char **why) {
    int bpp = ct == 2 ? 3 : ct == 4 ? 2 : 1;
    size_t row = (size_t)w * bpp, full = (size_t)w * 4, size = (size_t)h * (row + 1);
    uint8_t *raw = calloc(row + 8, 1), *rows = calloc(2, row), *zero = calloc(full, 1), *data = 0;
    const uint8_t *idat = 0;  // the image data: data, or the file in memory when it is one chunk
    uint8_t pal[256][4];
    int npal = 0, trns = 0, ok = 0, end = 0;
    uint16_t key[3] = { 0 };
    size_t n = 0, cap = 0;
    memset(pal, 0, sizeof pal);
    for (int i = 0; i < 256; i++) pal[i][3] = 255;
    *why = "corrupt PNG";
    if (!raw || !rows || !zero) { *why = "out of memory"; goto done; }
    uint8_t ck[8];
    while (!end) {
        if (fdg_png_get(s, ck, 8) != 8) {
            if (n) break;  // no IEND: the image data that is there may be whole
            *why = "corrupt PNG: the image data ends early"; goto done;
        }
        uint32_t len = fdg_png_rd32(ck);
        if (len > 0x7fffffffu) goto done;
        if (memcmp(ck + 4, "IDAT", 4) == 0) {
            if (ct == 3 && npal == 0) { *why = "corrupt PNG: no palette"; goto done; }
            if (!len) {
                // an empty chunk adds nothing
            } else if (!s->f && !n && s->n - s->at >= len) {
                idat = s->m + s->at; n = len; s->at += len;  // read in place, unless a second chunk follows
            } else {
                if (n + len > cap) {
                    cap = n + len > cap * 2 ? n + len : cap * 2;
                    uint8_t *d = realloc(data, cap);
                    if (!d) { *why = "out of memory"; goto done; }
                    if (!data && idat) memcpy(d, idat, n);
                    data = d;
                    idat = d;
                }
                if (fdg_png_get(s, data + n, len) != len) {
                    *why = "corrupt PNG: the image data ends early"; goto done;
                }
                n += len;
            }
        } else if (memcmp(ck + 4, "IEND", 4) == 0) {
            end = 1;
        } else if (memcmp(ck + 4, "PLTE", 4) == 0 && len <= 768 && len % 3 == 0) {
            uint8_t p[768];
            if (fdg_png_get(s, p, len) != len) goto done;
            npal = (int)len / 3;
            for (int i = 0; i < npal; i++) { pal[i][0] = p[i * 3]; pal[i][1] = p[i * 3 + 1]; pal[i][2] = p[i * 3 + 2]; }
        } else if (memcmp(ck + 4, "tRNS", 4) == 0 && len <= 256) {
            if (n) { *why = "corrupt PNG: tRNS after the image data"; goto done; }
            uint8_t t[256];
            if (fdg_png_get(s, t, len) != len) goto done;
            if (ct == 3) for (uint32_t i = 0; i < len; i++) pal[i][3] = t[i];
            else if (ct == 0 && len == 2) { trns = 1; key[0] = (uint16_t)(t[1]); }
            else if (ct == 2 && len == 6) { trns = 1; key[0] = t[1]; key[1] = t[3]; key[2] = t[5]; }
        } else {
            // other chunks are skipped, as by stb
            uint8_t skip[4096];
            for (uint32_t left = len; left;) {
                size_t k = left < sizeof skip ? left : sizeof skip;
                if (fdg_png_get(s, skip, k) != k) goto done;
                left -= (uint32_t)k;
            }
        }
        if (!end && fdg_png_get(s, ck, 4) != 4 && !n) goto done;  // CRC, not checked (as by stb)
    }
    if (!n) { *why = "corrupt PNG: no image data"; goto done; }
    uint8_t *at = out + full * (size_t)h - size;
    struct libdeflate_decompressor *d = libdeflate_alloc_decompressor();
    if (!d) { *why = "out of memory"; goto done; }
    size_t got = 0;
    enum libdeflate_result r = libdeflate_zlib_decompress(d, idat, n, at, size, &got);
    libdeflate_free_decompressor(d);
    // more data than the rows need is left out, as by stb: libdeflate refuses it, zlib stops when the rows are full
    if (r == LIBDEFLATE_INSUFFICIENT_SPACE && fdg_png_zlib_ok()) {
        fdg_png_zs z;
        memset(&z, 0, sizeof z);
        got = 0;
        if (fdg_png_z.init(&z, "1.2.11", (int)sizeof z) == 0) {
            z.next_in = idat;
            z.next_out = at;
            int e = 0;
            for (size_t left = n; !e && z.total_out < size;) {
                if (!z.avail_in) { unsigned k = left < (1u << 30) ? (unsigned)left : 1u << 30; z.avail_in = k; left -= k; }
                size_t room = size - (size_t)z.total_out;
                z.avail_out = room < (1u << 30) ? (unsigned)room : 1u << 30;
                e = fdg_png_z.inflate(&z, 0);
                if (e == 0 && !z.avail_in && !left && z.avail_out) e = 1;  // all input taken, rows not full
                if (e == 1 || e == -5) break;
            }
            got = (size_t)z.total_out;
            fdg_png_z.end(&z);
        }
    } else if (r != LIBDEFLATE_SUCCESS) goto done;
    if (got < size) { *why = "corrupt PNG: the image data ends early"; goto done; }
    for (int y = 0; y < h; y++) {
        uint8_t *x = at + (row + 1) * (size_t)y, *o = out + full * (size_t)y;
        if (x[0] > 4) goto done;
        if (ct == 2 && !trns) {
            // the last pixel reads a byte more: past the end of out in the last row, so that row is read from a copy
            if (y == h - 1) { memcpy(raw, x, row + 1); x = raw; }
            fdg_png_unfilter_to4(x[0], x + 1, o, y ? o - full : zero, w, 3);
        } else {
            uint8_t *cur = rows + row * (size_t)(y & 1), *prev = y ? rows + row * (size_t)(~y & 1) : zero;
            fdg_png_unfilter(x[0], x + 1, cur, prev, row, bpp);
            fdg_png_widen(ct, cur, o, w, pal, trns, key);
        }
    }
    ok = 1;
done:
    free(raw); free(rows); free(zero); free(data);
    return ok;
}

/* The pixels after fdg_png_head into out (w x h RGBA). 1 when done, 0 with a reason in *why. */
static int fdg_png_body(fdg_png_src *s, int w, int h, int ct, uint8_t *out, const char **why) {
    if (ct != 6) return fdg_png_body_whole(s, w, h, ct, out, why);
    int bpp = ct == 6 ? 4 : ct == 2 ? 3 : ct == 4 ? 2 : 1;
    size_t row = (size_t)w * bpp, full = (size_t)w * 4;
    uint8_t *raw = calloc(row + 2, 1), *rows = ct == 6 ? 0 : calloc(2, row), *zero = calloc(full, 1), *in = malloc(1 << 16);
    uint8_t pal[256][4];
    int npal = 0, trns = 0;
    uint16_t key[3] = { 0 };
    memset(pal, 0, sizeof pal);
    for (int i = 0; i < 256; i++) pal[i][3] = 255;
    fdg_png_zs z;
    memset(&z, 0, sizeof z);
    int ok = 0, zinit = 0, y = 0, end = 0, begun = 0;  // begun: image data was there
    size_t have = 0;  // bytes of the current row (filter byte first) inflated so far
    *why = "corrupt PNG";
    if (!raw || (ct != 6 && !rows) || !zero || !in) { *why = "out of memory"; goto done; }
    if (fdg_png_z.init(&z, "1.2.11", (int)sizeof z) != 0) { *why = "zlib failed"; goto done; }
    zinit = 1;
    uint8_t ck[12];
    while (y < h) {
        if (fdg_png_get(s, ck, 8) != 8) { *why = "corrupt PNG: the image data ends early"; goto done; }
        uint32_t len = fdg_png_rd32(ck);
        if (len > 0x7fffffffu) goto done;
        if (memcmp(ck + 4, "IDAT", 4) != 0) {
            if (memcmp(ck + 4, "IEND", 4) == 0) { *why = "corrupt PNG: the image data ends early"; goto done; }
            if (memcmp(ck + 4, "PLTE", 4) == 0 && len <= 768 && len % 3 == 0) {
                uint8_t p[768];
                if (fdg_png_get(s, p, len) != len) goto done;
                npal = (int)len / 3;
                for (int i = 0; i < npal; i++) { pal[i][0] = p[i * 3]; pal[i][1] = p[i * 3 + 1]; pal[i][2] = p[i * 3 + 2]; }
            } else if (memcmp(ck + 4, "tRNS", 4) == 0 && len <= 256) {
                if (ct == 2 && begun) { *why = "corrupt PNG: tRNS after the image data"; goto done; }  // rows went another way
                uint8_t t[256];
                if (fdg_png_get(s, t, len) != len) goto done;
                if (ct == 3) for (uint32_t i = 0; i < len; i++) pal[i][3] = t[i];
                else if (ct == 0 && len == 2) { trns = 1; key[0] = (uint16_t)(t[1]); }
                else if (ct == 2 && len == 6) { trns = 1; key[0] = t[1]; key[1] = t[3]; key[2] = t[5]; }
            } else {
                // other chunks are skipped, as by stb
                for (uint32_t left = len; left;) {
                    size_t k = left < (1 << 16) ? left : (1 << 16);
                    if (fdg_png_get(s, in, k) != k) goto done;
                    left -= (uint32_t)k;
                }
            }
            if (fdg_png_get(s, ck, 4) != 4) goto done;  // CRC, not checked (as by stb)
            continue;
        }
        if (ct == 3 && npal == 0) { *why = "corrupt PNG: no palette"; goto done; }
        begun = 1;
        for (uint32_t left = len; left && y < h;) {
            size_t k = left < (1 << 16) ? left : (1 << 16);
            if (fdg_png_get(s, in, k) != k) goto done;
            left -= (uint32_t)k;
            z.next_in = in; z.avail_in = (unsigned)k;
            // until zlib needs more input; a row that filled up may leave more output waiting in zlib
            while (y < h) {
                z.next_out = raw + have; z.avail_out = (unsigned)(row + 1 - have);
                int r = fdg_png_z.inflate(&z, 0);
                if (r == -5) break;  // Z_BUF_ERROR: no input left and none waiting
                if (r != 0 && r != 1) goto done;
                have = row + 1 - z.avail_out;
                int more = z.avail_out == 0;
                if (have == row + 1) {
                    // a whole row: unfilter, then widen to RGBA from the right so that it can be done in place
                    if (raw[0] > 4) goto done;
                    uint8_t *o = out + full * (size_t)y;
                    if (ct == 6) fdg_png_unfilter_to4(raw[0], raw + 1, o, y ? o - full : zero, w, 4);
                    else if (ct == 2 && !trns) fdg_png_unfilter_to4(raw[0], raw + 1, o, y ? o - full : zero, w, 3);
                    else {
                        uint8_t *cur = rows + row * (size_t)(y & 1), *prev = y ? rows + row * (size_t)(~y & 1) : zero;
                        fdg_png_unfilter(raw[0], raw + 1, cur, prev, row, bpp);
                        fdg_png_widen(ct, cur, o, w, pal, trns, key);
                    }
                    y++;
                    have = 0;
                }
                if (r == 1) { end = 1; break; }
                if (!more && z.avail_in == 0) break;
            }
            if (end && y < h) { *why = "corrupt PNG: the image data ends early"; goto done; }
        }
        if (y < h && fdg_png_get(s, ck, 4) != 4) goto done;
    }
    ok = 1;
done:
    if (zinit) fdg_png_z.end(&z);
    free(raw); free(rows); free(zero); free(in);
    return ok;
}
int fdg_png_body_file(FILE *f, int w, int h, int ct, uint8_t *out, const char **why) { fdg_png_src s = { f, 0, 0, 0 }; return fdg_png_body(&s, w, h, ct, out, why); }
int fdg_png_body_memory(const uint8_t *m, size_t n, int w, int h, int ct, uint8_t *out, const char **why) {
    fdg_png_src s = { 0, m, n, 33 };
    return fdg_png_body(&s, w, h, ct, out, why);
}
