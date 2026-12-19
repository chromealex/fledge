// JPEG files for the standard module `image` (std/image.c). Adapted from stb_image_write.h 1.16 (Sean Barrett and
// contributors, github.com/nothings/stb, public domain or MIT, vendor/stb/LICENSE.txt), which has it from Jon
// Olick's JPEG writer: the file layout, the quantisation and Huffman tables, the colour conversion, the rounding
// and the float DCT (AAN) are stb's. Written for Fledge: the DCT works on four columns at a time (vectors of 4
// floats) and leaves its coefficients transposed, so the tables are transposed to match; Huffman codes go out 32
// bits at a time; nonzero coefficients are found from a bit mask. Files are the same as stb's up to rounding.
// Part of the runtime library only.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef float fdg_jv __attribute__((vector_size(16)));
typedef int32_t fdg_ji __attribute__((vector_size(16)));
// four floats of a (0 to 3) and b (4 to 7)
#ifdef __clang__
#define FDG_MIX(a, b, i, j, k, l) __builtin_shufflevector(a, b, i, j, k, l)
#else // GCC has that one from 12 on; Ubuntu 22.04 comes with 11
#define FDG_MIX(a, b, i, j, k, l) __builtin_shuffle(a, b, (fdg_ji){ i, j, k, l })
#endif

typedef struct { uint8_t *p; size_t n, cap; uint64_t bits; int nb; int bad; } fdg_jo;

static void fdg_jo_room(fdg_jo *o, size_t more) {
    if (o->bad || o->n + more <= o->cap) return;
    size_t cap = o->cap ? o->cap * 2 : 1 << 16;
    while (cap < o->n + more) cap *= 2;
    uint8_t *p = realloc(o->p, cap);
    if (!p) { o->bad = 1; return; }
    o->p = p; o->cap = cap;
}
static void fdg_jo_bytes(fdg_jo *o, const void *d, size_t n) {
    fdg_jo_room(o, n);
    if (o->bad) return;
    memcpy(o->p + o->n, d, n);
    o->n += n;
}
static void fdg_jo_byte(fdg_jo *o, int b) { uint8_t c = (uint8_t)b; fdg_jo_bytes(o, &c, 1); }
// n bits of v (n <= 27), most significant first; a 0xFF byte of data is followed by 0. Room is made per block.
static inline void fdg_jo_put(fdg_jo *o, uint32_t v, int n) {
    o->bits = o->bits << n | v;
    o->nb += n;
    if (o->nb >= 32) {
        o->nb -= 32;
        uint32_t w = (uint32_t)(o->bits >> o->nb);
        uint8_t *q = o->p + o->n;
        // a byte of w is 0xFF when ~w has a zero byte
        uint32_t x = ~w;
        if (!((x - 0x01010101u) & ~x & 0x80808080u)) {
            q[0] = (uint8_t)(w >> 24); q[1] = (uint8_t)(w >> 16); q[2] = (uint8_t)(w >> 8); q[3] = (uint8_t)w;
            o->n += 4;
        } else {
            for (int s = 24; s >= 0; s -= 8) {
                uint8_t c = (uint8_t)(w >> s);
                *q++ = c;
                if (c == 0xFF) *q++ = 0;
            }
            o->n = (size_t)(q - o->p);
        }
    }
}

typedef struct { uint16_t code[256]; uint8_t len[256]; } fdg_jhuff;
// the canonical codes of a table given as counts per length (1 to 16) and values
static void fdg_jhuff_make(fdg_jhuff *h, const uint8_t *counts, const uint8_t *values) {
    memset(h, 0, sizeof *h);
    int code = 0, k = 0;
    for (int l = 1; l <= 16; l++) {
        for (int i = 0; i < counts[l - 1]; i++, k++) {
            h->code[values[k]] = (uint16_t)code++;
            h->len[values[k]] = (uint8_t)l;
        }
        code <<= 1;
    }
}

// the tables of JPEG's Annex K, as stb_image_write has them; std/lib/stb.c reads files without tables with them
const uint8_t fdg_j_dcl_n[16] = { 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0 };
const uint8_t fdg_j_dc_v[12] = { 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 };
const uint8_t fdg_j_acl_n[16] = { 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d };
const uint8_t fdg_j_acl_v[162] = {
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08,
    0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
    0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6,
    0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa
};
const uint8_t fdg_j_dcc_n[16] = { 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0 };
const uint8_t fdg_j_acc_n[16] = { 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77 };
const uint8_t fdg_j_acc_v[162] = {
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91,
    0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26,
    0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
    0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4,
    0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
    0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa
};
static const uint8_t fdg_j_zigzag[64] = { 0, 1, 5, 6, 14, 15, 27, 28, 2, 4, 7, 13, 16, 26, 29, 42, 3, 8, 12, 17, 25, 30, 41, 43, 9, 11, 18,
    24, 31, 40, 44, 53, 10, 19, 23, 32, 39, 45, 52, 54, 20, 22, 33, 38, 46, 51, 55, 60, 21, 34, 37, 47, 50, 56, 59, 61, 35, 36, 48, 49, 57, 58, 62, 63 };

// stb's DCT (AAN) on eight vectors: each lane is one column (or row) of four
static inline void fdg_j_dct(fdg_jv *d) {
    fdg_jv tmp0 = d[0] + d[7], tmp7 = d[0] - d[7], tmp1 = d[1] + d[6], tmp6 = d[1] - d[6];
    fdg_jv tmp2 = d[2] + d[5], tmp5 = d[2] - d[5], tmp3 = d[3] + d[4], tmp4 = d[3] - d[4];
    fdg_jv tmp10 = tmp0 + tmp3, tmp13 = tmp0 - tmp3, tmp11 = tmp1 + tmp2, tmp12 = tmp1 - tmp2;
    d[0] = tmp10 + tmp11;
    d[4] = tmp10 - tmp11;
    fdg_jv z1 = (tmp12 + tmp13) * 0.707106781f;
    d[2] = tmp13 + z1;
    d[6] = tmp13 - z1;
    tmp10 = tmp4 + tmp5;
    tmp11 = tmp5 + tmp6;
    tmp12 = tmp6 + tmp7;
    fdg_jv z5 = (tmp10 - tmp12) * 0.382683433f;
    fdg_jv z2 = tmp10 * 0.541196100f + z5;
    fdg_jv z4 = tmp12 * 1.306562965f + z5;
    fdg_jv z3 = tmp11 * 0.707106781f;
    fdg_jv z11 = tmp7 + z3, z13 = tmp7 - z3;
    d[5] = z13 + z2;
    d[3] = z13 - z2;
    d[1] = z11 + z4;
    d[7] = z11 - z4;
}
// 4 x 4 transpose of a, b, c, d
static inline void fdg_j_t4(fdg_jv *a, fdg_jv *b, fdg_jv *c, fdg_jv *d) {
    fdg_jv t0 = FDG_MIX(*a, *b, 0, 4, 1, 5), t1 = FDG_MIX(*a, *b, 2, 6, 3, 7);
    fdg_jv t2 = FDG_MIX(*c, *d, 0, 4, 1, 5), t3 = FDG_MIX(*c, *d, 2, 6, 3, 7);
    *a = FDG_MIX(t0, t2, 0, 1, 4, 5);
    *b = FDG_MIX(t0, t2, 2, 3, 6, 7);
    *c = FDG_MIX(t1, t3, 0, 1, 4, 5);
    *d = FDG_MIX(t1, t3, 2, 3, 6, 7);
}

typedef struct {
    float q[2][64];  // 1 / (quantiser x AAN scale), transposed: [0] luma, [1] chroma
    uint8_t zz[64];  // where coefficient k (transposed) goes in zigzag order
    fdg_jhuff dc[2], ac[2];
} fdg_jenc;

/* One block of 8 x 8 values (rows of 8 floats, centred on 0): DCT, quantisation and Huffman codes. Returns the
   quantised DC value, which the next block of the component codes as a difference. */
static int fdg_j_block(fdg_jo *o, const fdg_jenc *e, int t, const float *b, int dc) {
    fdg_jv lo[8], hi[8];
    for (int r = 0; r < 8; r++) { memcpy(&lo[r], b + r * 8, 16); memcpy(&hi[r], b + r * 8 + 4, 16); }
    // columns: lane c of lo[r] is (r, c)
    fdg_j_dct(lo);
    fdg_j_dct(hi);
    // transpose, so that the lanes run along the rows, then the same along rows
    fdg_jv a[8], c[8];
    a[0] = lo[0]; a[1] = lo[1]; a[2] = lo[2]; a[3] = lo[3];
    fdg_j_t4(&a[0], &a[1], &a[2], &a[3]);
    a[4] = lo[4]; a[5] = lo[5]; a[6] = lo[6]; a[7] = lo[7];
    fdg_j_t4(&a[4], &a[5], &a[6], &a[7]);
    c[0] = hi[0]; c[1] = hi[1]; c[2] = hi[2]; c[3] = hi[3];
    fdg_j_t4(&c[0], &c[1], &c[2], &c[3]);
    c[4] = hi[4]; c[5] = hi[5]; c[6] = hi[6]; c[7] = hi[7];
    fdg_j_t4(&c[4], &c[5], &c[6], &c[7]);
    // now a[k] lane j: column k (0-3) of row j (j from the first half: rows 0-3 in a[0..3], rows 4-7 in a[4..7])
    fdg_jv x[8], y[8];
    for (int k = 0; k < 4; k++) { x[k] = a[k]; y[k] = a[k + 4]; x[k + 4] = c[k]; y[k + 4] = c[k + 4]; }
    // x[k] lane j = (row j, column k), y[k] lane j = (row 4 + j, column k): the DCT over k is along a row
    fdg_j_dct(x);
    fdg_j_dct(y);
    // x[v] lane j: coefficient (row j, frequency v); kept as k = v * 8 + j (transposed)
    int32_t du[64];
    const float *q = e->q[t];
    for (int v = 0; v < 8; v++) {
        for (int h = 0; h < 2; h++) {
            fdg_jv f, m;
            memcpy(&m, q + v * 8 + h * 4, 16);
            f = (h ? y[v] : x[v]) * m;
            // round half away from zero, as stb: v + 0.5 or v - 0.5, then toward zero
            fdg_ji half = (fdg_ji)(fdg_jv){ 0.5f, 0.5f, 0.5f, 0.5f } | ((fdg_ji)f & (int32_t)0x80000000);
            fdg_ji r = __builtin_convertvector(f + (fdg_jv)half, fdg_ji);
            for (int j = 0; j < 4; j++) du[e->zz[v * 8 + h * 4 + j]] = r[j];
        }
    }
    const fdg_jhuff *hd = &e->dc[t], *ha = &e->ac[t];
    int diff = du[0] - dc;
    if (diff == 0) fdg_jo_put(o, hd->code[0], hd->len[0]);
    else {
        uint32_t m = (uint32_t)(diff < 0 ? -diff : diff);
        int n = 32 - __builtin_clz(m);
        uint32_t bits = (uint32_t)(diff < 0 ? diff - 1 : diff) & ((1u << n) - 1);
        fdg_jo_put(o, (uint32_t)hd->code[n] << n | bits, hd->len[n] + n);
    }
    uint64_t nz = 0;
    for (int i = 1; i < 64; i++) nz |= (uint64_t)(du[i] != 0) << i;
    int last = 0;
    while (nz) {
        int i = __builtin_ctzll(nz);
        nz &= nz - 1;
        int run = i - last - 1;
        while (run >= 16) { fdg_jo_put(o, ha->code[0xF0], ha->len[0xF0]); run -= 16; }
        int v = du[i];
        uint32_t m = (uint32_t)(v < 0 ? -v : v);
        int n = 32 - __builtin_clz(m);
        uint32_t bits = (uint32_t)(v < 0 ? v - 1 : v) & ((1u << n) - 1);
        int s = run << 4 | n;
        fdg_jo_put(o, (uint32_t)ha->code[s] << n | bits, ha->len[s] + n);
        last = i;
    }
    if (last != 63) fdg_jo_put(o, ha->code[0], ha->len[0]);
    return du[0];
}

// Y, U and V of n pixels of RGBA at px (each 4 bytes), as stb_image_write
static inline void fdg_j_yuv(const uint8_t *px, int n, float *Y, float *U, float *V) {
    for (int i = 0; i < n; i++) {
        float r = px[i * 4], g = px[i * 4 + 1], b = px[i * 4 + 2];
        Y[i] = +0.29900f * r + 0.58700f * g + 0.11400f * b - 128;
        U[i] = -0.16874f * r - 0.33126f * g + 0.50000f * b;
        V[i] = +0.50000f * r - 0.41869f * g - 0.08131f * b;
    }
}
// size x size pixels from (x, y) into Y, U, V (rows of size), repeating the last row and column past the edge
static void fdg_j_mcu(const uint8_t *px, int w, int h, int x, int y, int size, float *Y, float *U, float *V) {
    uint8_t tmp[16 * 4];
    for (int r = 0; r < size; r++) {
        const uint8_t *row = px + (size_t)(y + r < h ? y + r : h - 1) * w * 4;
        const uint8_t *src = row + (size_t)x * 4;
        if (x + size > w) {
            for (int c = 0; c < size; c++) memcpy(tmp + c * 4, row + (size_t)(x + c < w ? x + c : w - 1) * 4, 4);
            src = tmp;
        }
        fdg_j_yuv(src, size, Y + r * size, U + r * size, V + r * size);
    }
}

/* The bytes of a JPEG file of w x h RGBA pixels (malloc'd, *len of them; alpha is left out), or NULL when memory
   runs out. quality 1 to 100 (0: 90). */
unsigned char *fdg_jpeg_encode(const unsigned char *px, int w, int h, int quality, int64_t *len) {
    static const int YQT[] = { 16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22,
        37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99 };
    static const int UVQT[] = { 17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99 };
    static const float aasf[] = { 1.0f * 2.828427125f, 1.387039845f * 2.828427125f, 1.306562965f * 2.828427125f, 1.175875602f * 2.828427125f,
        1.0f * 2.828427125f, 0.785694958f * 2.828427125f, 0.541196100f * 2.828427125f, 0.275899379f * 2.828427125f };
    if (w <= 0 || h <= 0 || w > 65535 || h > 65535) return 0;
    fdg_jenc *e = malloc(sizeof *e);
    if (!e) return 0;
    quality = quality ? quality : 90;
    int sub = quality <= 90;
    quality = quality < 1 ? 1 : quality > 100 ? 100 : quality;
    quality = quality < 50 ? 5000 / quality : 200 - quality * 2;
    uint8_t yt[64], uvt[64];
    for (int i = 0; i < 64; i++) {
        int a = (YQT[i] * quality + 50) / 100, b = (UVQT[i] * quality + 50) / 100;
        yt[fdg_j_zigzag[i]] = (uint8_t)(a < 1 ? 1 : a > 255 ? 255 : a);
        uvt[fdg_j_zigzag[i]] = (uint8_t)(b < 1 ? 1 : b > 255 ? 255 : b);
    }
    for (int row = 0; row < 8; row++)
        for (int col = 0; col < 8; col++) {
            int k = row * 8 + col, t = col * 8 + row;  // t: where the DCT leaves (row, col)
            e->q[0][t] = 1 / (yt[fdg_j_zigzag[k]] * aasf[row] * aasf[col]);
            e->q[1][t] = 1 / (uvt[fdg_j_zigzag[k]] * aasf[row] * aasf[col]);
            e->zz[t] = fdg_j_zigzag[k];
        }
    fdg_jhuff_make(&e->dc[0], fdg_j_dcl_n, fdg_j_dc_v);
    fdg_jhuff_make(&e->ac[0], fdg_j_acl_n, fdg_j_acl_v);
    fdg_jhuff_make(&e->dc[1], fdg_j_dcc_n, fdg_j_dc_v);
    fdg_jhuff_make(&e->ac[1], fdg_j_acc_n, fdg_j_acc_v);

    fdg_jo o = { 0 };
    static const uint8_t head0[] = { 0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, 'J', 'F', 'I', 'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 0xFF, 0xDB, 0, 0x84, 0 };
    static const uint8_t head2[] = { 0xFF, 0xDA, 0, 0xC, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 0x3F, 0 };
    const uint8_t head1[] = { 0xFF, 0xC0, 0, 0x11, 8, (uint8_t)(h >> 8), (uint8_t)h, (uint8_t)(w >> 8), (uint8_t)w,
        3, 1, (uint8_t)(sub ? 0x22 : 0x11), 0, 2, 0x11, 1, 3, 0x11, 1, 0xFF, 0xC4, 0x01, 0xA2, 0 };
    fdg_jo_bytes(&o, head0, sizeof head0);
    fdg_jo_bytes(&o, yt, 64);
    fdg_jo_byte(&o, 1);
    fdg_jo_bytes(&o, uvt, 64);
    fdg_jo_bytes(&o, head1, sizeof head1);
    fdg_jo_bytes(&o, fdg_j_dcl_n, 16);
    fdg_jo_bytes(&o, fdg_j_dc_v, 12);
    fdg_jo_byte(&o, 0x10);
    fdg_jo_bytes(&o, fdg_j_acl_n, 16);
    fdg_jo_bytes(&o, fdg_j_acl_v, 162);
    fdg_jo_byte(&o, 1);
    fdg_jo_bytes(&o, fdg_j_dcc_n, 16);
    fdg_jo_bytes(&o, fdg_j_dc_v, 12);
    fdg_jo_byte(&o, 0x11);
    fdg_jo_bytes(&o, fdg_j_acc_n, 16);
    fdg_jo_bytes(&o, fdg_j_acc_v, 162);
    fdg_jo_bytes(&o, head2, sizeof head2);

    int dy = 0, du = 0, dv = 0;
    float Y[256], U[256], V[256], blk[64], su[64], sv[64];
    int size = sub ? 16 : 8;
    for (int y = 0; y < h && !o.bad; y += size) {
        for (int x = 0; x < w; x += size) {
            fdg_jo_room(&o, 6 * 1024);  // the most that six blocks can take
            if (o.bad) break;
            fdg_j_mcu(px, w, h, x, y, size, Y, U, V);
            if (sub) {
                for (int b = 0; b < 4; b++) {
                    const float *s = Y + (b >> 1) * 128 + (b & 1) * 8;
                    for (int r = 0; r < 8; r++) memcpy(blk + r * 8, s + r * 16, 32);
                    dy = fdg_j_block(&o, e, 0, blk, dy);
                }
                for (int yy = 0, pos = 0; yy < 8; yy++)
                    for (int xx = 0; xx < 8; xx++, pos++) {
                        int j = yy * 32 + xx * 2;
                        su[pos] = (U[j] + U[j + 1] + U[j + 16] + U[j + 17]) * 0.25f;
                        sv[pos] = (V[j] + V[j + 1] + V[j + 16] + V[j + 17]) * 0.25f;
                    }
                du = fdg_j_block(&o, e, 1, su, du);
                dv = fdg_j_block(&o, e, 1, sv, dv);
            } else {
                dy = fdg_j_block(&o, e, 0, Y, dy);
                du = fdg_j_block(&o, e, 1, U, du);
                dv = fdg_j_block(&o, e, 1, V, dv);
            }
        }
    }
    fdg_jo_room(&o, 16);
    if (!o.bad) {
        fdg_jo_put(&o, 0x7F, 7);  // ones up to the next byte
        while (o.nb >= 8) {
            o.nb -= 8;
            uint8_t c = (uint8_t)(o.bits >> o.nb);
            o.p[o.n++] = c;
            if (c == 0xFF) o.p[o.n++] = 0;
        }
        fdg_jo_byte(&o, 0xFF);
        fdg_jo_byte(&o, 0xD9);
    }
    free(e);
    if (o.bad) { free(o.p); return 0; }
    *len = (int64_t)o.n;
    return o.p;
}
