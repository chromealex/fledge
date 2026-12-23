// Calls the vector code of the product for tests/asm/diff.fdg. tests/asm_ref.sh makes simd.h and the part_*.c files
// next to a copy of this file: the sources themselves, with fdg_ renamed so that they don't meet the ones in
// Fledge's runtime library. A part that this version of the repository lacks is left out (sh_has).
// Every buffer lies against memory that can't be read: just after a guard page (place 0 to 15: that many bytes
// after it) or just before one (place 16), so a read or write outside it stops the program.
#include "simd.h"
#if defined(__clang__)
#pragma clang fp contract(off) // as the runtime library and release builds
#elif defined(__GNUC__)
#pragma GCC optimize("fp-contract=off")
#endif
#ifdef _WIN32
#include <windows.h>
#undef far // names that windows.h takes away
#undef near
#else
#include <sys/mman.h>
#include <unistd.h>
#endif

// encoding.c makes its results in texts of the runtime; those functions aren't called here
#define tn_module_room sh_module_room
#define tn_module_room_end sh_module_room_end
#include "part_encoding.c"
char *sh_module_room(int64_t n) { (void)n; abort(); }
void sh_module_room_end(char *p, int64_t k) { (void)p; (void)k; abort(); }
#if __has_include("part_crypto.c")
#ifdef _WIN32
#define sched_yield() SwitchToThread()
#else
#include <sched.h>
#endif
#include "part_crypto.c"
#define HAS_CRYPTO 1
#endif
#if __has_include("part_jpeg.c")
#include "part_jpeg.c"
#define HAS_JPEG 1
#endif
#if __has_include("part_png.c")
#include "part_png.c"   // with the CRC instructions of the processor
#undef __ARM_FEATURE_CRC32
#include "part_png_c.c" // without
// the PNG reader inflates with libdeflate (std/lib/deflate.c), which is not part of these tests: weak stand-ins,
// which the runtime library's own replace where it is linked
__attribute__((weak)) struct libdeflate_decompressor *libdeflate_alloc_decompressor(void) { return 0; }
__attribute__((weak)) void libdeflate_free_decompressor(struct libdeflate_decompressor *d) { (void)d; }
__attribute__((weak)) enum libdeflate_result libdeflate_zlib_decompress(struct libdeflate_decompressor *d, const void *in, size_t n, void *out, size_t avail, size_t *got) { (void)d; (void)in; (void)n; (void)out; (void)avail; (void)got; return LIBDEFLATE_BAD_DATA; }
#define HAS_PNG 1
#endif
#if __has_include("part_inflate.c")
#include "part_inflate.c"
#define HAS_INFLATE 1
#endif
#if __has_include("part_image.c")
#include <math.h>
#include "part_image.c"
#define HAS_RESIZE 1
#endif
#if __has_include("part_audio.c")
#include "part_audio.c"
#define HAS_MIX 1
#endif
#define STB_IMAGE_IMPLEMENTATION
#define STB_IMAGE_STATIC
#if defined(__aarch64__)
#define STBI_NEON
#endif
#include "part_stb.h"
#if __has_include("part_stbw.h")
#define STB_IMAGE_WRITE_IMPLEMENTATION
#define STB_IMAGE_WRITE_STATIC
#include "part_stbw.h"
#define HAS_STBW 1
#endif

// ---- guarded buffers
#define ROOM (1 << 21)
static uint8_t *arena[4];
static uint8_t *place(int a, const void *from, size_t n, int how) {
    if (!arena[a]) {
        size_t page = 65536; // a multiple of every page size in use
#ifdef _WIN32
        uint8_t *p = VirtualAlloc(0, ROOM + 2 * page, MEM_RESERVE, PAGE_NOACCESS);
        if (!p || !VirtualAlloc(p + page, ROOM, MEM_COMMIT, PAGE_READWRITE)) abort();
#else
        uint8_t *p = mmap(0, ROOM + 2 * page, PROT_NONE, MAP_PRIVATE | MAP_ANON, -1, 0);
        if (p == MAP_FAILED || mprotect(p + page, ROOM, PROT_READ | PROT_WRITE)) abort();
#endif
        arena[a] = p + page;
    }
    if (n + 128 > ROOM) { fprintf(stderr, "shim: buffer too large\n"); abort(); }
    uint8_t *p = how >= 16 ? arena[a] + ROOM - n : arena[a] + how;
    if (from) memcpy(p, from, n);
    else memset(how >= 16 ? p - 64 : p, 0xA5, n + 64); // an output, with 64 bytes on its open side
    return p;
}
// whether the 64 bytes on the open side of an output are as they were
static int clean(const uint8_t *p, size_t n, int how) {
    const uint8_t *q = how >= 16 ? p - 64 : p + n;
    for (int i = 0; i < 64; i++) if (q[i] != 0xA5) return 0;
    return 1;
}
#define SPILL (-1000000000LL) // the result when a function wrote outside its output
static int64_t give(int64_t r, uint8_t *o, size_t room, int how, uint8_t *out, size_t n) {
    if (!clean(o, room, how)) return SPILL;
    memcpy(out, o, n);
    return r;
}

// ---- what is here
// the highest level of vector code: 0 none, 1 NEON or SSE2, 2 AVX2 (ASM_LEVEL=2 where CPUID hides it, under Rosetta)
int32_t sh_level(void) { const char *e = getenv("ASM_LEVEL"); return e ? atoi(e) : tn_simd_init(); }
int32_t sh_has(int32_t part) {
    switch (part) {
#ifdef HAS_CRYPTO
    case 0: return 1;
    case 1: return cr_sha_level() != 0; // SHA instructions
#endif
#ifdef HAS_JPEG
    case 2: return 1;
#endif
#ifdef HAS_PNG
    case 3: return 1;
#endif
#ifdef HAS_MIX
    case 9: return 1;
#endif
#if defined(STBI_NEON) || defined(STBI_SSE2)
    case 4: return 1;
#endif
#ifdef HAS_STBW
    case 5: return 1;
#endif
#ifdef HAS_RESIZE
    case 6: return 1;
#endif
#ifdef HAS_INFLATE
    case 7: return 1;
#if FI_PMULL || FI_CLMUL
    case 8: return fi_can_fold(); // carry-less products
#endif
#endif
    default: return 0;
    }
}
const char *sh_arch(void) {
#if defined(TN_NEON)
    return "arm64";
#elif defined(TN_X86)
    return "x86-64";
#else
    return "no vector code";
#endif
}

// ---- src/runtime.c
int64_t sh_memmem(int32_t level, const uint8_t *h, int32_t hn, int32_t hp, const uint8_t *n, int32_t nn, int32_t np) {
    const char *a = (const char *)place(0, h, hn, hp), *b = (const char *)place(1, n, nn, np);
    tn_simd_level = level;
    const char *r = tn_memmem_fast(a, hn, b, nn);
    return r ? r - a : -1;
}
int64_t sh_sets3(int32_t level, const uint8_t *h, int32_t hn, int32_t hp, const uint8_t *sets) {
    uint8_t tab[6][16];
    const uint8_t (*s)[256] = (const uint8_t (*)[256])sets;
    tn_sets3_tables(s, tab);
    tn_simd_level = level;
    return (int64_t)tn_sets3_fast(place(0, h, hn, hp), hn, s, (const uint8_t (*)[16])tab);
}

// ---- std/encoding.c; the output has room for exactly the most that the function may write
int64_t sh_base64(int32_t level, const uint8_t *s, int32_t n, int32_t sp, uint8_t *out, int32_t op, _Bool url) {
    size_t room = 4 * (((size_t)n + 2) / 3);
    uint8_t *o = place(1, 0, room, op);
    tn_simd_level = level;
    int64_t r = (int64_t)en_base64(place(0, s, n, sp), n, o, url);
    return give(r, o, room, op, out, (size_t)r);
}
int64_t sh_from_base64(int32_t level, const uint8_t *s, int32_t n, int32_t sp, uint8_t *out, int32_t op, _Bool url) {
    size_t room = 3 * ((size_t)n / 4) + 3;
    uint8_t *o = place(1, 0, room, op);
    tn_simd_level = level;
    int64_t r = en_from_base64(place(0, s, n, sp), n, o, url);
    return give(r, o, room, op, out, r < 0 ? 0 : (size_t)r);
}
int64_t sh_hex(int32_t level, const uint8_t *s, int32_t n, int32_t sp, uint8_t *out, int32_t op) {
    size_t room = 2 * (size_t)n;
    uint8_t *o = place(1, 0, room, op);
    tn_simd_level = level;
    int64_t r = (int64_t)en_hex(place(0, s, n, sp), n, o);
    return give(r, o, room, op, out, (size_t)r);
}
int64_t sh_from_hex(int32_t level, const uint8_t *s, int32_t n, int32_t sp, uint8_t *out, int32_t op) {
    size_t room = (size_t)n / 2;
    uint8_t *o = place(1, 0, room, op);
    tn_simd_level = level;
    int64_t r = en_from_hex(place(0, s, n, sp), n, o);
    return give(r, o, room, op, out, r < 0 ? 0 : (size_t)r);
}
_Bool sh_is_utf8(const uint8_t *s, int32_t n, int32_t sp) { return en_is_utf8(place(0, s, n, sp), n); }

// ---- std/crypto.c: the state after n blocks; level 0 the C version, else the SHA instructions
void sh_sha256(int32_t level, uint32_t *state, const uint8_t *p, int32_t blocks, int32_t pp) {
#ifdef HAS_CRYPTO
    const uint8_t *input = place(0, p, (size_t)blocks * 64, pp);
    if (level) cr_sha256_blocks(state, input, blocks);
    else cr_sha256_c(state, input, blocks);
#endif
}

// ---- std/lib/jpeg.c
// the DCT of four columns of eight numbers: column c is d[c], d[c + 4], ...
void sh_jpeg_dct(float *d) {
#ifdef HAS_JPEG
    shf_jv v[8];
    memcpy(v, d, 128);
    shf_j_dct(v);
    memcpy(d, v, 128);
#endif
}
// One block of values b with the factors q (by row and column), as fdg_jpeg_encode sets its tables up, then 7 bits
// of 1; gives the whole bytes to out and their number. dc[0]: the last DC value in, this one out
int64_t sh_jpeg_block(int32_t chroma, const float *b, const float *q, int32_t *dc, uint8_t *out) {
#ifdef HAS_JPEG
    static shf_jenc e;
    for (int row = 0; row < 8; row++)
        for (int col = 0; col < 8; col++) {
            e.q[chroma][col * 8 + row] = q[row * 8 + col];
            e.zz[col * 8 + row] = shf_j_zigzag[row * 8 + col];
        }
    shf_jhuff_make(&e.dc[0], shf_j_dcl_n, shf_j_dc_v);
    shf_jhuff_make(&e.ac[0], shf_j_acl_n, shf_j_acl_v);
    shf_jhuff_make(&e.dc[1], shf_j_dcc_n, shf_j_dc_v);
    shf_jhuff_make(&e.ac[1], shf_j_acc_n, shf_j_acc_v);
    shf_jo o = { 0 };
    shf_jo_room(&o, 1024);
    dc[0] = shf_j_block(&o, &e, chroma, (const float *)place(0, b, 256, 16), dc[0]);
    shf_jo_put(&o, 127, 7);
    for (; o.nb >= 8; o.nb -= 8) {
        int c = (int)(o.bits >> (o.nb - 8) & 255);
        shf_jo_byte(&o, c);
        if (c == 255) shf_jo_byte(&o, 0);
    }
    memcpy(out, o.p, o.n);
    int64_t n = (int64_t)o.n;
    free(o.p);
    return n;
#else
    return 0;
#endif
}

// ---- std/lib/png.c
int64_t sh_crc32(int32_t level, int64_t c, const uint8_t *p, int32_t n, int32_t pp) {
#ifdef HAS_PNG
    const uint8_t *d = place(0, p, n, pp);
    return level ? shf_png_crc((uint32_t)c, d, n) : shg_png_crc((uint32_t)c, d, n);
#else
    return 0;
#endif
}
int64_t sh_adler32(int64_t a, const uint8_t *p, int32_t n, int32_t pp) {
#ifdef HAS_PNG
    return shf_png_adler((uint32_t)a, place(0, p, n, pp), n);
#else
    return 0;
#endif
}
int64_t sh_png_filter(int32_t f, const uint8_t *x, const uint8_t *up, int32_t n, int32_t bpp, int32_t pp, uint8_t *out) {
#ifdef HAS_PNG
    uint8_t *o = place(2, 0, n, pp);
    int64_t r = (int64_t)shf_png_filter(f, place(0, x, n, pp), place(1, up, n, pp), n, (size_t)bpp, o);
    return give(r, o, n, pp, out, n);
#else
    return 0;
#endif
}

// filter f undone for a row of w pixels of bpp bytes (3 or 4), up and out RGBA. The reader may look at one byte after
// the filtered ones, and has it.
int64_t sh_png_unfilter(int32_t f, const uint8_t *x, const uint8_t *up, int32_t w, int32_t bpp, int32_t pp, uint8_t *out) {
#ifdef HAS_PNG
    size_t n = (size_t)w * 4;
    uint8_t *o = place(2, 0, n, pp);
    if (bpp == 3) shf_png_unfilter_to4(f, place(0, x, (size_t)w * 3 + 1, pp), o, place(1, up, n, pp), w, 3);
    else shf_png_unfilter_to4(f, place(0, x, n, pp), o, place(1, up, n, pp), w, 4);
    return give(0, o, n, pp, out, n);
#else
    return -1;
#endif
}

// ---- std/audio.c: n samples of one channel, times gain, added to `frames` frames of dst from frame `at` on
int64_t sh_mix(const float *dst, int32_t frames, int32_t channels, const float *src, int32_t n, int32_t sch, int32_t at, float gain, int32_t pp, float *out) {
#ifdef HAS_MIX
    size_t size = (size_t)frames * channels * 4;
    float *d = (float *)place(2, dst, size, pp);
    shf_audio_mix(d, frames, channels, (const float *)place(0, src, (size_t)n * sch * 4, pp), n, sch, at, gain);
    memcpy(out, d, size);
    return 0;
#else
    return -1;
#endif
}

// ---- vendor/stb/stb_image_write.h: filter f (1 to 4) of a row of n bytes, 4 a pixel, after its first pixel, into
// out[0..n - 4); gives the sum that picks the filter, of these bytes
int64_t sh_stbw_filter(int32_t f, const uint8_t *x, const uint8_t *up, int32_t n, int32_t pp, uint8_t *out) {
#ifdef HAS_STBW
    const uint8_t *a = place(0, x, n, pp), *b = place(1, up, n, pp);
    signed char *o = (signed char *)place(2, 0, n - 4, pp);
    if (f == 1) shw_png_subtract(o, a + 4, a, n - 4);
    if (f == 2) shw_png_subtract(o, a + 4, b + 4, n - 4);
    if (f == 3) shw_png_average(o, a + 4, a, b + 4, n - 4);
    if (f == 4) shw_png_paeth(o, a + 4, a, b + 4, b, n - 4);
    int64_t r = (int64_t)shw_png_score(o, n - 4);
    return give(r, (uint8_t *)o, n - 4, pp, out, n - 4);
#else
    return 0;
#endif
}

// ---- vendor/stb/stb_image.h; level 0: stb's own C version, 1: its vector code
int32_t sh_idct(int32_t level, const int16_t *d, int32_t stride, uint8_t *out) {
    _Alignas(16) short data[64];
    memcpy(data, d, 128);
    uint8_t *o = place(0, 0, (size_t)stride * 7 + 8, 16);
#if defined(STBI_NEON) || defined(STBI_SSE2)
    if (level) stbi__idct_simd(o, stride, data);
    else
#endif
    stbi__idct_block(o, stride, data);
    int ok = clean(o, 0, 16);
    for (int y = 0; y < 8; y++) {
        memcpy(out + 8 * y, o + stride * y, 8);
        for (int x = 8; x < stride && y < 7; x++) ok &= o[stride * y + x] == 0xA5;
    }
    return ok;
}
int64_t sh_ycbcr(int32_t level, const uint8_t *y, const uint8_t *cb, const uint8_t *cr, int32_t n, int32_t pp, uint8_t *out) {
    uint8_t *o = place(3, 0, (size_t)n * 4, pp), *a = place(0, y, n, pp), *b = place(1, cb, n, pp), *c = place(2, cr, n, pp);
#if defined(STBI_NEON) || defined(STBI_SSE2)
    if (level) stbi__YCbCr_to_RGB_simd(o, a, b, c, n, 4);
    else
#endif
    stbi__YCbCr_to_RGB_row(o, a, b, c, n, 4);
    return give(0, o, (size_t)n * 4, pp, out, (size_t)n * 4);
}
int64_t sh_upsample(int32_t level, const uint8_t *near_, const uint8_t *far_, int32_t n, int32_t pp, uint8_t *out) {
    uint8_t *o = place(2, 0, (size_t)n * 2, pp), *a = place(0, near_, n, pp), *b = place(1, far_, n, pp);
#if defined(STBI_NEON) || defined(STBI_SSE2)
    if (level) stbi__resample_row_hv_2_simd(o, a, b, n, 2);
    else
#endif
    stbi__resample_row_hv_2(o, a, b, n, 2);
    return give(0, o, (size_t)n * 2, pp, out, (size_t)n * 2);
}

// ---- std/image.c: a row of sw pixels scaled to dw; output pixel x adds count[x] pixels from first[x] on, times the
// weights w[x * taps ..]. The weights end at the guard page.
int64_t sh_resize_row(const uint8_t *row, int32_t sw, int32_t dw, const int32_t *first, const int32_t *count, const int16_t *w, int32_t taps, int32_t pp, uint8_t *out) {
#ifdef HAS_RESIZE
    uint8_t *o = place(2, 0, (size_t)dw * 4, pp), *r = place(0, row, (size_t)sw * 4, pp);
    shf_image_kernel k = { (int32_t *)first, (int32_t *)count, (int16_t *)place(1, w, (size_t)dw * taps * 2, 16), taps };
    shf_image_resize_row(r, o, dw, &k);
    return give(0, o, (size_t)dw * 4, pp, out, (size_t)dw * 4);
#else
    return -1;
#endif
}

// ---- std/inflate.c
// level 0 without carry-less products, 1 as the module does it, 2 always with them (16 bytes at least)
int64_t sh_inflate_crc(int32_t level, int64_t c, const uint8_t *p, int32_t n, int32_t pp) {
#ifdef HAS_INFLATE
    const uint8_t *d = place(0, p, n, pp);
#if FI_PMULL || FI_CLMUL
    if (level == 2) return (uint32_t)~fi_crc_fold(~(uint32_t)c, d, n);
#endif
    return level ? fi_crc((uint32_t)c, d, n) : (uint32_t)~fi_crc_bytes(~(uint32_t)c, d, n);
#else
    return 0;
#endif
}
int64_t sh_inflate_adler(int64_t a, const uint8_t *p, int32_t n, int32_t pp) {
#ifdef HAS_INFLATE
    return fi_adler((uint32_t)a, place(0, p, n, pp), n);
#else
    return 0;
#endif
}
// the `dist` bytes of old, then a match of len bytes at that distance, which may write 31 more; out gets both
int64_t sh_inflate_near(const uint8_t *old, int32_t dist, int32_t len, int32_t pp, uint8_t *out) {
#ifdef HAS_INFLATE
    size_t room = (size_t)dist + len + 31;
    uint8_t *o = place(2, 0, room, pp);
    memcpy(o, old, dist);
    fi_copy_near(o + dist, dist, len);
    return give(0, o, room, pp, out, (size_t)dist + len);
#else
    return 0;
#endif
}
// 16 bytes of the n bytes at b, from one place to another that may overlap it
int64_t sh_inflate_move(const uint8_t *b, int32_t n, int32_t to, int32_t from, int32_t pp, uint8_t *out) {
#ifdef HAS_INFLATE
    uint8_t *o = place(2, 0, n, pp);
    memcpy(o, b, n);
    fi_move16(o + to, o + from);
    return give(0, o, n, pp, out, n);
#else
    return 0;
#endif
}

int64_t sh_f32_bits(float x) { uint32_t b; memcpy(&b, &x, 4); return b; }
