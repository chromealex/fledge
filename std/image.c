// C side of the standard module `image` (std/image.fdg). Pixels are RGBA, 4 bytes each, rows top to bottom.
// Decoding and encoding come from the vendored stb libraries (std/lib/stb.c); PNG files are read and written by
// std/lib/png.c, JPEG files written by std/lib/jpeg.c; resizing is here.
#ifdef __ARM_NEON
#include <arm_neon.h>
#elif defined(__SSE2__)
#include <emmintrin.h>
#endif
#include <math.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);
#ifdef _WIN32
#include <wchar.h>
wchar_t *tn_wide(const char *path); // the runtime's: as UTF-16, 0 with errno if it is no UTF-8
static FILE *fdg_image_fopen(const char *path, const char *how) { // paths are UTF-8
    wchar_t *w = tn_wide(path), m[4] = { (wchar_t)how[0], (wchar_t)how[1] };
    FILE *f = w ? _wfopen(w, m) : 0;
    int e = errno; free(w); errno = e;
    return f;
}
#else
#define fdg_image_fopen fopen
#endif

unsigned char *stbi_load(const char *filename, int *x, int *y, int *comp, int req_comp);
unsigned char *stbi_load_from_memory(const unsigned char *buffer, int len, int *x, int *y, int *comp, int req_comp);
const char *stbi_failure_reason(void);
void stbi_image_free(void *p);
typedef void fdg_image_out(void *context, void *data, int size);
// std/lib/png.c
unsigned char *fdg_png_encode(const unsigned char *px, int w, int h, int64_t *len);
unsigned char *fdg_png_encode_small(const unsigned char *px, int w, int h, int64_t *len);  // std/lib/pngsmall.c
// std/lib/jpeg.c
unsigned char *fdg_jpeg_encode(const unsigned char *px, int w, int h, int quality, int64_t *len);
int stbi_write_bmp_to_func(fdg_image_out *f, void *c, int w, int h, int comp, const void *data);
int stbi_write_tga_to_func(fdg_image_out *f, void *c, int w, int h, int comp, const void *data);

static _Thread_local char fdg_image_err[256];
static void fdg_image_fail(const char *what, const char *why) {
    size_t n = strlen(what), m = why ? strlen(why) : 0;
    if (n > 120) n = 120;
    if (m > 120) m = 120;
    memcpy(fdg_image_err, what, n);
    memcpy(fdg_image_err + n, ": ", 2);
    memcpy(fdg_image_err + n + 2, why ? why : "", m);
    fdg_image_err[n + 2 + m] = 0;
}
const char *fdg_image_error(void) { return fdg_image_err; }
_Bool fdg_image_null(const void *p) { return p == 0; }

// std/lib/png.c and std/lib/stb.c: PNG and JPEG straight into the pixels of the Fledge array
int fdg_png_head_file(FILE *f, int *w, int *h, int *ctype);
int fdg_png_head_memory(const unsigned char *m, size_t n, int *w, int *h, int *ctype);
int fdg_png_body_file(FILE *f, int w, int h, int ct, unsigned char *out, const char **why);
int fdg_png_body_memory(const unsigned char *m, size_t n, int w, int h, int ct, unsigned char *out, const char **why);
int fdg_jpeg_into_file(FILE *f, unsigned char *out, int w, int h);
int fdg_jpeg_into_memory(const unsigned char *data, int len, unsigned char *out, int w, int h);
int stbi_info_from_file(FILE *f, int *x, int *y, int *comp);
int stbi_info_from_memory(const unsigned char *buffer, int len, int *x, int *y, int *comp);
unsigned char *stbi_load_from_file(FILE *f, int *x, int *y, int *comp, int req_comp);

/* A decoded image or an encoded file, held by Fledge as a ptr until it is copied out. Pictures are decoded in
   two steps: the first reads the size, Fledge makes the array, the second decodes into it (fdg_image_buf_take).
   kind 0: the bytes are in p (stb set: from stb); 1: a PNG and 2: a JPEG still to decode, from f (the picture
   starts at `at`) or from mem (own: freed with the buffer). */
typedef struct {
    int32_t w, h; int64_t len, cap; unsigned char *p; int stb;
    int kind, ct; FILE *f; long at; const unsigned char *mem; unsigned char *own; int64_t n; char what[128];
} fdg_image_buf;

static fdg_image_buf *fdg_image_wrap(unsigned char *px, int w, int h, const char *what) {
    if (!px) { fdg_image_fail(what, stbi_failure_reason()); return 0; }
    if ((int64_t)w * h * 4 > 2147483647) { stbi_image_free(px); fdg_image_fail(what, "image too large"); return 0; }
    fdg_image_buf *b = calloc(1, sizeof *b);
    b->w = w; b->h = h; b->len = (int64_t)w * h * 4; b->p = px; b->stb = 1;
    fdg_image_err[0] = 0;
    return b;
}
// a PNG or JPEG to decode later, when its size is known and fits
static fdg_image_buf *fdg_image_later(int kind, int w, int h, int ct, const char *what) {
    if ((int64_t)w * h * 4 > 2147483647) { fdg_image_fail(what, "image too large"); return 0; }
    fdg_image_buf *b = calloc(1, sizeof *b);
    if (!b) { fdg_image_fail(what, "out of memory"); return 0; }
    b->w = w; b->h = h; b->len = (int64_t)w * h * 4; b->kind = kind; b->ct = ct;
    snprintf(b->what, sizeof b->what, "%s", what);
    fdg_image_err[0] = 0;
    return b;
}
static int fdg_image_is_png(const unsigned char *m, int64_t n) { return n >= 3 && m[0] == 137 && m[1] == 'P' && m[2] == 'N'; }
static int fdg_image_is_jpeg(const unsigned char *m, int64_t n) { return n >= 2 && m[0] == 0xFF && m[1] == 0xD8; }

// own: data was made here and is freed; otherwise it stays alive until fdg_image_buf_take
static void *fdg_image_from_memory(const unsigned char *data, int64_t n, unsigned char *own, const char *what) {
    int w = 0, h = 0, c;
    if (n > 2147483647) { free(own); fdg_image_fail(what, "data too large"); return 0; }
    int kind = fdg_image_is_png(data, n) && fdg_png_head_memory(data, (size_t)n, &w, &h, &c) ? 1
             : fdg_image_is_jpeg(data, n) && stbi_info_from_memory(data, (int)n, &w, &h, &c) ? 2 : 0;
    if (kind) {
        fdg_image_buf *b = fdg_image_later(kind, w, h, c, what);
        if (b) { b->mem = data; b->n = n; b->own = own; }
        else free(own);
        return b;
    }
    unsigned char *px = stbi_load_from_memory(data, (int)n, &w, &h, &c, 4);  // before reading w and h: C may evaluate arguments in any order
    free(own);
    return fdg_image_wrap(px, w, h, what);
}
// A pipe cannot go back to its start, which the decoders need: all of it is read first, at most 2 GB.
static void *fdg_image_from_pipe(FILE *f, const unsigned char *start, size_t n, const char *path) {
    size_t cap = 1 << 16;
    unsigned char *m = malloc(cap);
    if (m) memcpy(m, start, n);
    while (m && n <= INT32_MAX) {
        size_t k = fread(m + n, 1, cap - n, f);
        if (k == 0) break;
        n += k;
        if (n < cap) continue;
        unsigned char *more = realloc(m, cap *= 2);
        if (!more) free(m);
        m = more;
    }
    fclose(f);
    if (!m) { fdg_image_fail(path, "out of memory"); return 0; }
    return fdg_image_from_memory(m, (int64_t)n, m, path);
}
void *fdg_image_load(const char *path) {
    tn_cap_path(path, 0);
    FILE *f = fdg_image_fopen(path, "rb");
    if (!f) { fdg_image_fail(path, "Unable to open file"); return 0; }
    long at = ftell(f);
    unsigned char sig[3] = { 0 };
    size_t got = fread(sig, 1, 3, f);
    // files too short for stb's way back to the start of a file go the same way
    if (at < 0 || got < 3 || fseek(f, at, SEEK_SET) != 0) return fdg_image_from_pipe(f, sig, got, path);
    int w = 0, h = 0, c;
    int kind = fdg_image_is_png(sig, (int64_t)got) && fdg_png_head_file(f, &w, &h, &c) ? 1 : 0;
    if (!kind && fseek(f, at, SEEK_SET) == 0 && fdg_image_is_jpeg(sig, (int64_t)got) && stbi_info_from_file(f, &w, &h, &c)) kind = 2;
    if (kind) {
        fdg_image_buf *b = fdg_image_later(kind, w, h, c, path);
        if (b) { b->f = f; b->at = at; }
        else fclose(f);
        return b;
    }
    fseek(f, at, SEEK_SET);
    unsigned char *px = stbi_load_from_file(f, &w, &h, &c, 4);
    fclose(f);
    return fdg_image_wrap(px, w, h, path);
}
// data stays alive until fdg_image_buf_take: Fledge holds it in decode()
void *fdg_image_decode(const unsigned char *data, int64_t n) { return fdg_image_from_memory(data, n, 0, "decode"); }
int32_t fdg_image_buf_w(fdg_image_buf *b) { return b->w; }
int32_t fdg_image_buf_h(fdg_image_buf *b) { return b->h; }
int64_t fdg_image_buf_len(fdg_image_buf *b) { return b->len; }
// decodes or copies the bytes into `to` (made by Fledge with buf_len items) and frees the buffer; false on a
// broken file, with the reason in fdg_image_error
_Bool fdg_image_buf_take(fdg_image_buf *b, unsigned char *to) {
    _Bool ok = 1;
    if (b->kind == 1) {
        const char *why = "";
        ok = b->f ? fdg_png_body_file(b->f, b->w, b->h, b->ct, to, &why) : fdg_png_body_memory(b->mem, (size_t)b->n, b->w, b->h, b->ct, to, &why);
        if (!ok) fdg_image_fail(b->what, why);
    } else if (b->kind == 2) {
        int r = b->f ? fdg_jpeg_into_file(b->f, to, b->w, b->h) : fdg_jpeg_into_memory(b->mem, (int)b->n, to, b->w, b->h);
        if (r < 0) {
            // a progressive or CMYK file: stb's whole decoder, then a copy
            int w = 0, h = 0, c;
            unsigned char *px = 0;
            if (b->f) { fseek(b->f, b->at, SEEK_SET); px = stbi_load_from_file(b->f, &w, &h, &c, 4); }
            else px = stbi_load_from_memory(b->mem, (int)b->n, &w, &h, &c, 4);
            r = px && w == b->w && h == b->h;
            if (r) memcpy(to, px, (size_t)b->len);
            if (px) stbi_image_free(px);
        }
        ok = r == 1;
        if (!ok) fdg_image_fail(b->what, stbi_failure_reason());
    } else if (b->len) memcpy(to, b->p, (size_t)b->len);
    if (b->f) fclose(b->f);
    free(b->own);
    if (b->p) { if (b->stb) stbi_image_free(b->p); else free(b->p); }
    free(b);
    if (ok) fdg_image_err[0] = 0;
    return ok;
}

static void fdg_image_append(void *ctx, void *data, int size) {
    fdg_image_buf *b = ctx;
    if (b->len + size > b->cap) {
        int64_t cap = b->cap ? b->cap * 2 : 65536;
        while (cap < b->len + size) cap *= 2;
        unsigned char *p = realloc(b->p, (size_t)cap);
        if (!p) return;
        b->p = p; b->cap = cap;
    }
    memcpy(b->p + b->len, data, (size_t)size);
    b->len += size;
}
// format: 1 PNG, 2 JPEG, 3 BMP, 4 TGA. NULL when encoding fails.
void *fdg_image_encode(const unsigned char *px, int32_t w, int32_t h, int32_t format, int32_t quality) {
    fdg_image_buf *b = calloc(1, sizeof *b);
    if (!b) { fdg_image_fail("encode", "out of memory"); return 0; }
    int ok = 0;
    if (w > 0 && h > 0 && w <= INT32_MAX / 4) {
        if (format == 1) { b->p = fdg_png_encode(px, w, h, &b->len); b->cap = b->len; ok = b->p != 0; }
        else if (format == 2) { b->p = fdg_jpeg_encode(px, w, h, quality, &b->len); b->cap = b->len; ok = b->p != 0; }
        else if (format == 3) ok = stbi_write_bmp_to_func(fdg_image_append, b, w, h, 4, px);
        else if (format == 4) ok = stbi_write_tga_to_func(fdg_image_append, b, w, h, 4, px);
    }
    if (!ok) { free(b->p); free(b); fdg_image_fail("encode", w > 0 && h > 0 ? "cannot encode" : "empty image"); return 0; }
    fdg_image_err[0] = 0;
    return b;
}

// a PNG file at the smallest size (std/lib/pngsmall.c); NULL when that fails
void *fdg_image_encode_small(const unsigned char *px, int32_t w, int32_t h) {
    fdg_image_buf *b = calloc(1, sizeof *b);
    if (!b) { fdg_image_fail("encode_small", "out of memory"); return 0; }
    if (w > 0 && h > 0 && w <= INT32_MAX / 4) b->p = fdg_png_encode_small(px, w, h, &b->len);
    if (!b->p) { free(b); fdg_image_fail("encode_small", w > 0 && h > 0 ? "cannot encode" : "empty image"); return 0; }
    b->cap = b->len;
    fdg_image_err[0] = 0;
    return b;
}

// Separable resampling with a triangle filter that widens when shrinking (as Pillow's BILINEAR):
// every source pixel counts, so downscaling does not alias. Weights are 14-bit fixed point.
typedef struct { int32_t *first, *count; int16_t *w; int taps; } fdg_image_kernel;

static void fdg_image_oom(void) {
    fprintf(stderr, "{\"ok\":false,\"error\":{\"code\":\"FDG1010\",\"message\":\"out of memory\"}}\n");
    exit(101);
}
static fdg_image_kernel fdg_image_weights(int src, int dst) {
    fdg_image_kernel k;
    double scale = (double)src / dst, support = scale > 1 ? scale : 1;
    k.taps = (int)ceil(support) * 2 + 1;
    k.first = malloc(sizeof(int32_t) * dst);
    k.count = malloc(sizeof(int32_t) * dst);
    k.w = calloc((size_t)dst * k.taps, sizeof(int16_t));
    double *tmp = malloc(sizeof(double) * k.taps);
    if (!k.first || !k.count || !k.w || !tmp) fdg_image_oom();
    for (int i = 0; i < dst; i++) {
        double center = (i + 0.5) * scale, total = 0;
        int a = (int)floor(center - support), b = (int)ceil(center + support);
        if (a < 0) a = 0;
        if (b > src) b = src;
        if (b - a > k.taps) b = a + k.taps;
        for (int j = a; j < b; j++) {
            double x = fabs((j + 0.5 - center) / support), v = x < 1 ? 1 - x : 0;
            tmp[j - a] = v;
            total += v;
        }
        // integer weights that add up to exactly 1 << 14
        int sum = 0, big = 0;
        for (int j = a; j < b; j++) {
            int v = total > 0 ? (int)floor(tmp[j - a] / total * 16384 + 0.5) : 0;
            k.w[(size_t)i * k.taps + (j - a)] = (int16_t)v;
            sum += v;
            if (v > k.w[(size_t)i * k.taps + big]) big = j - a;
        }
        if (b > a) k.w[(size_t)i * k.taps + big] += (int16_t)(16384 - sum);
        k.first[i] = a;
        k.count[i] = b > a ? b - a : 0;
    }
    free(tmp);
    return k;
}
static void fdg_image_kernel_free(fdg_image_kernel k) { free(k.first); free(k.count); free(k.w); }
static inline unsigned char fdg_image_clamp(int32_t v) {
    v = (v + 8192) >> 14;
    return v < 0 ? 0 : v > 255 ? 255 : (unsigned char)v;
}

// One row of the source, scaled to the new width.
static void fdg_image_resize_row(const unsigned char *row, unsigned char *out, int dw, const fdg_image_kernel *k) {
    for (int x = 0; x < dw; x++, out += 4) {
        const int16_t *w = k->w + (size_t)x * k->taps;
        const unsigned char *p = row + (size_t)k->first[x] * 4;
        int j = 0, n = k->count[x];
#ifdef __ARM_NEON
        int32x4_t s = vdupq_n_s32(0);
        for (; j + 4 <= n; j += 4, p += 16) {
            uint8x16_t v = vld1q_u8(p);
            int16x8_t a = vreinterpretq_s16_u16(vmovl_u8(vget_low_u8(v))), b = vreinterpretq_s16_u16(vmovl_u8(vget_high_u8(v)));
            int16x4_t f = vld1_s16(w + j);
            s = vmlal_lane_s16(s, vget_low_s16(a), f, 0);
            s = vmlal_lane_s16(s, vget_high_s16(a), f, 1);
            s = vmlal_lane_s16(s, vget_low_s16(b), f, 2);
            s = vmlal_lane_s16(s, vget_high_s16(b), f, 3);
        }
        for (; j < n; j++, p += 4) {
            uint32_t v;
            memcpy(&v, p, 4);
            s = vmlal_n_s16(s, vget_low_s16(vreinterpretq_s16_u16(vmovl_u8(vcreate_u8(v)))), w[j]);
        }
        uint16x4_t h = vqrshrun_n_s32(s, 14);  // as fdg_image_clamp
        uint32_t o = vget_lane_u32(vreinterpret_u32_u8(vqmovn_u16(vcombine_u16(h, h))), 0);
        memcpy(out, &o, 4);
#elif defined(__SSE2__)
        __m128i s = _mm_setzero_si128(), zero = s;
        for (; j < n; j += 2, p += 8) {  // two pixels at a time: r r g g b b a a times the two weights in turn
            int last = j + 1 == n;
            uint32_t a, b = 0;
            memcpy(&a, p, 4);
            if (!last) memcpy(&b, p + 4, 4);
            __m128i v = _mm_unpacklo_epi8(_mm_unpacklo_epi8(_mm_cvtsi32_si128((int)a), _mm_cvtsi32_si128((int)b)), zero);
            s = _mm_add_epi32(s, _mm_madd_epi16(v, _mm_set1_epi32((int)((uint32_t)(uint16_t)w[j] | (last ? 0 : (uint32_t)(uint16_t)w[j + 1] << 16)))));
        }
        s = _mm_srai_epi32(_mm_add_epi32(s, _mm_set1_epi32(8192)), 14);  // as fdg_image_clamp
        s = _mm_packs_epi32(s, s);
        uint32_t o = (uint32_t)_mm_cvtsi128_si32(_mm_packus_epi16(s, s));
        memcpy(out, &o, 4);
#else
        int32_t r = 0, g = 0, b = 0, a = 0;
        for (; j < n; j++, p += 4) { r += p[0] * w[j]; g += p[1] * w[j]; b += p[2] * w[j]; a += p[3] * w[j]; }
        out[0] = fdg_image_clamp(r); out[1] = fdg_image_clamp(g); out[2] = fdg_image_clamp(b); out[3] = fdg_image_clamp(a);
#endif
    }
}
// Rows are scaled to the new width first. Only those that the next output row needs are kept, in a ring.
void fdg_image_resize(const unsigned char *src, int32_t sw, int32_t sh, unsigned char *dst, int32_t dw, int32_t dh) {
    if (sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0) return;
    fdg_image_kernel kx = fdg_image_weights(sw, dw), ky = fdg_image_weights(sh, dh);
    size_t line = (size_t)dw * 4;
    unsigned char *ring = malloc(line * ky.taps);
    const unsigned char **rows = malloc(sizeof *rows * ky.taps);
    if (!ring || !rows) fdg_image_oom();
    int have = 0;  // rows of the source before this one are scaled
    for (int y = 0; y < dh; y++) {
        const int16_t *w = ky.w + (size_t)y * ky.taps;
        int first = ky.first[y], n = ky.count[y];
        if (have < first) have = first;
        for (; have < first + n; have++) fdg_image_resize_row(src + (size_t)have * sw * 4, ring + line * (have % ky.taps), dw, &kx);
        for (int j = 0; j < n; j++) rows[j] = ring + line * ((first + j) % ky.taps);
        unsigned char *out = dst + (size_t)y * line;
        for (size_t i = 0; i < line; i += 64) {  // 16 pixels at a time through all rows
            int m = line - i < 64 ? (int)(line - i) : 64;
            int32_t acc[64] = { 0 };
            for (int j = 0; j < n; j++) {
                const unsigned char *p = rows[j] + i;
                int16_t f = w[j];
                if (m == 64) for (int k = 0; k < 64; k++) acc[k] += p[k] * f;
                else for (int k = 0; k < m; k++) acc[k] += p[k] * f;
            }
            for (int k = 0; k < m; k++) out[i + k] = fdg_image_clamp(acc[k]);
        }
    }
    free(rows);
    free(ring);
    fdg_image_kernel_free(kx);
    fdg_image_kernel_free(ky);
}

// Grey by ITU-R 601 luma, in place; alpha stays.
void fdg_image_gray(unsigned char *px, int64_t n) {
    for (int64_t i = 0; i + 3 < n; i += 4) {
        unsigned char v = (unsigned char)((px[i] * 299 + px[i + 1] * 587 + px[i + 2] * 114 + 500) / 1000);
        px[i] = px[i + 1] = px[i + 2] = v;
    }
}

// Draws src at (x, y) on dst, blending by the alpha of src; parts outside dst are left out.
void fdg_image_paste(unsigned char *dst, int32_t dw, int32_t dh, const unsigned char *src, int32_t sw, int32_t sh, int32_t x, int32_t y) {
    // 64 bits: -x and x + sw may not fit in 32
    int64_t x0 = x < 0 ? -(int64_t)x : 0, y0 = y < 0 ? -(int64_t)y : 0, x1 = sw, y1 = sh;
    if (x + x1 > dw) x1 = (int64_t)dw - x;
    if (y + y1 > dh) y1 = (int64_t)dh - y;
    if (x0 >= x1) return;
    for (int64_t sy = y0; sy < y1; sy++) {
        const unsigned char *s = src + (sy * sw + x0) * 4;
        unsigned char *d = dst + ((sy + y) * dw + x0 + x) * 4;
        for (int64_t sx = x0; sx < x1; sx++, s += 4, d += 4) {
            unsigned a = s[3];
            if (a == 255) { memcpy(d, s, 4); continue; }
            if (a == 0) continue;
            unsigned na = 255 - a;
            d[0] = (unsigned char)((s[0] * a + d[0] * na + 127) / 255);
            d[1] = (unsigned char)((s[1] * a + d[1] * na + 127) / 255);
            d[2] = (unsigned char)((s[2] * a + d[2] * na + 127) / 255);
            d[3] = (unsigned char)(a + (d[3] * na + 127) / 255);
        }
    }
}

// Copies the rectangle (x, y, w, h) of src, which lies inside it, to dst.
void fdg_image_crop(const unsigned char *src, int32_t sw, unsigned char *dst, int32_t x, int32_t y, int32_t w, int32_t h) {
    for (int r = 0; r < h; r++) memcpy(dst + (size_t)r * w * 4, src + ((size_t)(y + r) * sw + x) * 4, (size_t)w * 4);
}

// Fills n bytes of RGBA pixels with one colour 0xRRGGBBAA.
void fdg_image_fill(unsigned char *px, int64_t n, int64_t rgba) {
    uint32_t c = (uint32_t)rgba;
    unsigned char q[4] = { (unsigned char)(c >> 24), (unsigned char)(c >> 16), (unsigned char)(c >> 8), (unsigned char)c };
    uint32_t v;
    memcpy(&v, q, 4);
    for (int64_t i = 0; i + 3 < n; i += 4) memcpy(px + i, &v, 4);
}

// Encodes and writes a file; false with a reason in fdg_image_error when that fails.
_Bool fdg_image_write(const char *path, const unsigned char *px, int32_t w, int32_t h, int32_t format, int32_t quality) {
    tn_cap_path(path, 1);
    fdg_image_buf *b = fdg_image_encode(px, w, h, format, quality);
    if (!b) return 0;
    FILE *f = fdg_image_fopen(path, "wb");
    _Bool ok = f && fwrite(b->p, 1, (size_t)b->len, f) == (size_t)b->len;
    if (f && fclose(f) != 0) ok = 0;
    free(b->p);
    free(b);
    if (!ok) fdg_image_fail(path, "cannot write the file");
    return ok;
}
