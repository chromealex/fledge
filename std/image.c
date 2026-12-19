// C side of the standard module `image` (std/image.fdg). Pixels are RGBA, 4 bytes each, rows top to bottom.
// Decoding and encoding come from the vendored stb libraries (std/lib/stb.c); resizing is here.
#include <math.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);

unsigned char *stbi_load(const char *filename, int *x, int *y, int *comp, int req_comp);
unsigned char *stbi_load_from_memory(const unsigned char *buffer, int len, int *x, int *y, int *comp, int req_comp);
const char *stbi_failure_reason(void);
void stbi_image_free(void *p);
typedef void fdg_image_out(void *context, void *data, int size);
unsigned char *stbi_write_png_to_mem(const unsigned char *pixels, int stride_bytes, int x, int y, int n, int *out_len);
int stbi_write_jpg_to_func(fdg_image_out *f, void *c, int w, int h, int comp, const void *data, int quality);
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

// A decoded image or an encoded file, held by Fledge as a ptr until it is copied out.
typedef struct { int32_t w, h; int64_t len, cap; unsigned char *p; int stb; } fdg_image_buf;

static fdg_image_buf *fdg_image_wrap(unsigned char *px, int w, int h, const char *what) {
    if (!px) { fdg_image_fail(what, stbi_failure_reason()); return 0; }
    if ((int64_t)w * h * 4 > 2147483647) { stbi_image_free(px); fdg_image_fail(what, "image too large"); return 0; }
    fdg_image_buf *b = calloc(1, sizeof *b);
    b->w = w; b->h = h; b->len = (int64_t)w * h * 4; b->p = px; b->stb = 1;
    fdg_image_err[0] = 0;
    return b;
}
void *fdg_image_load(const char *path) {
    tn_cap_path(path, 0);
    int w = 0, h = 0, c;
    unsigned char *px = stbi_load(path, &w, &h, &c, 4); // before reading w and h: C may evaluate arguments in any order
    return fdg_image_wrap(px, w, h, path);
}
void *fdg_image_decode(const unsigned char *data, int64_t n) {
    int w = 0, h = 0, c;
    if (n > 2147483647) { fdg_image_fail("decode", "data too large"); return 0; }
    unsigned char *px = stbi_load_from_memory(data, (int)n, &w, &h, &c, 4);
    return fdg_image_wrap(px, w, h, "decode");
}
int32_t fdg_image_buf_w(fdg_image_buf *b) { return b->w; }
int32_t fdg_image_buf_h(fdg_image_buf *b) { return b->h; }
int64_t fdg_image_buf_len(fdg_image_buf *b) { return b->len; }
// copies the bytes into `to` (made by Fledge with buf_len items) and frees the buffer
void fdg_image_buf_take(fdg_image_buf *b, unsigned char *to) {
    if (b->len) memcpy(to, b->p, (size_t)b->len);
    if (b->stb) stbi_image_free(b->p); else free(b->p);
    free(b);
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
        if (format == 1) {
            int len = 0;
            // stb already owns a complete PNG buffer. Transfer it directly
            // instead of copying through the output callback and freeing it.
            b->p = stbi_write_png_to_mem(px, w * 4, w, h, 4, &len);
            ok = b->p != NULL && len > 0;
            if (ok) b->len = b->cap = len;
        }
        else if (format == 2) ok = stbi_write_jpg_to_func(fdg_image_append, b, w, h, 4, px, quality);
        else if (format == 3) ok = stbi_write_bmp_to_func(fdg_image_append, b, w, h, 4, px);
        else if (format == 4) ok = stbi_write_tga_to_func(fdg_image_append, b, w, h, 4, px);
    }
    if (!ok) { free(b->p); free(b); fdg_image_fail("encode", w > 0 && h > 0 ? "cannot encode" : "empty image"); return 0; }
    fdg_image_err[0] = 0;
    return b;
}

// Separable resampling with a triangle filter that widens when shrinking (as Pillow's BILINEAR):
// every source pixel counts, so downscaling does not alias. Weights are 14-bit fixed point.
typedef struct { int32_t *first, *count; int16_t *w; int taps; } fdg_image_kernel;

static fdg_image_kernel fdg_image_weights(int src, int dst) {
    fdg_image_kernel k;
    double scale = (double)src / dst, support = scale > 1 ? scale : 1;
    k.taps = (int)ceil(support) * 2 + 1;
    k.first = malloc(sizeof(int32_t) * dst);
    k.count = malloc(sizeof(int32_t) * dst);
    k.w = calloc((size_t)dst * k.taps, sizeof(int16_t));
    double *tmp = malloc(sizeof(double) * k.taps);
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

void fdg_image_resize(const unsigned char *src, int32_t sw, int32_t sh, unsigned char *dst, int32_t dw, int32_t dh) {
    if (sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0) return;
    fdg_image_kernel kx = fdg_image_weights(sw, dw), ky = fdg_image_weights(sh, dh);
    unsigned char *mid = malloc((size_t)dw * sh * 4); // horizontal pass first: rows of the source, new width
    for (int y = 0; y < sh; y++) {
        const unsigned char *row = src + (size_t)y * sw * 4;
        unsigned char *out = mid + (size_t)y * dw * 4;
        for (int x = 0; x < dw; x++) {
            int32_t r = 0, g = 0, b = 0, a = 0;
            const int16_t *w = kx.w + (size_t)x * kx.taps;
            const unsigned char *p = row + (size_t)kx.first[x] * 4;
            for (int j = 0; j < kx.count[x]; j++, p += 4) {
                r += p[0] * w[j]; g += p[1] * w[j]; b += p[2] * w[j]; a += p[3] * w[j];
            }
            out[x * 4] = fdg_image_clamp(r); out[x * 4 + 1] = fdg_image_clamp(g);
            out[x * 4 + 2] = fdg_image_clamp(b); out[x * 4 + 3] = fdg_image_clamp(a);
        }
    }
    int32_t *acc = malloc(sizeof(int32_t) * (size_t)dw * 4);
    for (int y = 0; y < dh; y++) {
        memset(acc, 0, sizeof(int32_t) * (size_t)dw * 4);
        const int16_t *w = ky.w + (size_t)y * ky.taps;
        for (int j = 0; j < ky.count[y]; j++) {
            const unsigned char *p = mid + (size_t)(ky.first[y] + j) * dw * 4;
            int32_t wj = w[j];
            for (int i = 0; i < dw * 4; i++) acc[i] += p[i] * wj;
        }
        unsigned char *out = dst + (size_t)y * dw * 4;
        for (int i = 0; i < dw * 4; i++) out[i] = fdg_image_clamp(acc[i]);
    }
    free(acc);
    free(mid);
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
    FILE *f = fopen(path, "wb");
    _Bool ok = f && fwrite(b->p, 1, (size_t)b->len, f) == (size_t)b->len;
    if (f && fclose(f) != 0) ok = 0;
    free(b->p);
    free(b);
    if (!ok) fdg_image_fail(path, "cannot write the file");
    return ok;
}
