// Fuzzer of the PNG and JPEG readers of `image` (std/image.c, std/lib/png.c, std/lib/stb.c) under ASan and UBSan.
// Every input is decoded from a block of exactly its size, twice with different old contents of memory (so a byte
// nobody wrote shows), and once from a file; all three must agree. The mutator knows JPEG segments and PNG chunks
// (the pixels are unpacked, changed and packed again). Built and run by tests/image_fuzz.sh: with libFuzzer
// (-fsanitize=fuzzer) or, with -DFUZZ_MAIN, a driver of its own without coverage.
// IMAGE_PLANT=1 tests/image_fuzz.sh checks that it finds out-of-bounds accesses put into copies of the sources.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>
#include <zlib.h>
#ifndef _WIN32
#include <unistd.h>
#endif
static unsigned char old = 0xA5;
static void *fz_malloc(size_t n) { void *p = malloc(n); if (p) memset(p, old, n < 1 << 20 ? n : 1 << 20); return p; }
#if defined(__SANITIZE_ADDRESS__) || (defined(__has_feature) && __has_feature(address_sanitizer))
#include <sanitizer/asan_interface.h>
#define FDG_JPEG_GUARD(p, n) __asan_poison_memory_region(p, n)
#define FDG_JPEG_UNGUARD(p, n) __asan_unpoison_memory_region(p, n)
#endif
#define malloc(n) fz_malloc(n)
#define FDG_JPEG_BUF 131  // at least the 128 bytes that stb reads ahead
#include IMAGE_SRC(stb.c)
// the vendored writer has functions of these names too; the library compiles the two apart
#define fdg_png_score fz_png_score
#define fdg_png_paeth fz_png_paeth
#include IMAGE_SRC(deflate.c)  // libdeflate, with which png.c inflates; before png.c, which includes its header
#include IMAGE_SRC(deflate_compress.c)  // its compressor, for encode_small
#include IMAGE_SRC(pngsmall.c)  // encode_small, which image.c calls
#include IMAGE_SRC(png.c)
#include IMAGE_SRC(jpeg.c)
#include IMAGE_SRC(image.c)
#undef malloc
void tn_cap_path(const char *path, int32_t how) { (void)path; (void)how; }

#define OUT_MAX (1 << 24)
static const uint8_t *given; static size_t given_n;
static void stop(const char *why) {  // with the input, so that it can be kept as a test
    fprintf(stderr, "FAIL: %s\ninput of %zu bytes: ", why, given_n);
    for (size_t i = 0; i < given_n; i++) fprintf(stderr, "%02x", given[i]);
    fprintf(stderr, "\n");
    abort();
}
static size_t size_max = OUT_MAX;
static long done[3];  // refused, broken, pictures
// 0 refused, 1 broken, 2 a picture in *out
static int decode(const uint8_t *data, size_t n, unsigned char fill, unsigned char **out, size_t *len) {
    old = fill;
    unsigned char *m = malloc(n ? n : 1);
    memcpy(m, data, n);
    fdg_image_buf *b = fdg_image_decode(m, (int64_t)n);
    int r = 0;
    *out = 0;
    if (b) {
        if (b->w < 1 || b->h < 1 || b->w > 1 << 24 || b->h > 1 << 24 || b->len != (int64_t)b->w * b->h * 4 || b->len > 2147483647) stop("a size past the limits");
        r = 1;
        *len = (size_t)b->len;
        if (*len <= size_max) {
            *out = malloc(*len);
            memset(*out, fill, *len);
            if (fdg_image_buf_take(b, *out)) r = 2;
        } else { if (b->p) stbi_image_free(b->p); free(b); }
    }
    free(m);
    return r;
}
#ifndef _WIN32
static int decode_file(const uint8_t *data, size_t n, unsigned char *out, size_t len) {
    // a real file: fmemopen refuses to go past the end, which stb does when a segment claims too much
    static FILE *f;
    if (!f && !(f = tmpfile())) stop("no temporary file");
    for (int tries = 0;; tries++) {  // a disk that is full for a moment says nothing about the reader
        rewind(f);
        clearerr(f);
        if (fwrite(data, 1, n, f) == n && fflush(f) == 0 && ftruncate(fileno(f), (off_t)n) == 0) break;
        if (tries == 0 || tries == 300) perror("the temporary file");
        if (tries == 300) stop("cannot write the temporary file");
        sleep(1);
    }
    rewind(f);
    int w = 0, h = 0, c = 0, r = -2;
    const char *why;
    if (fdg_image_is_png(data, (int64_t)n)) { if (fdg_png_head_file(f, &w, &h, &c) && (size_t)w * h * 4 == len) r = fdg_png_body_file(f, w, h, c, out, &why); }
    else if (stbi_info_from_file(f, &w, &h, &c) && (size_t)w * h * 4 == len) r = fdg_jpeg_into_file(f, out, w, h);
    return r;
}
#endif
int LLVMFuzzerTestOneInput(const uint8_t *data, size_t n) {
    if (!fdg_image_is_png(data, (int64_t)n) && !fdg_image_is_jpeg(data, (int64_t)n)) return 0;
    unsigned char *a, *b;
    size_t la = 0, lb = 0;
    given = data; given_n = n;
    int ra = decode(data, n, 0xA5, &a, &la), rb = decode(data, n, 0x5A, &b, &lb);
    if (ra != rb || la != lb) stop("two decodes differ in their answer");
    if (ra == 2 && memcmp(a, b, la) != 0) stop("the picture shows old contents of memory");
#ifndef _WIN32
    if (a && n) {
        int rf = decode_file(data, n, b, la);
        if (rf >= 0 && (rf == 1) != (ra == 2)) stop("the file and the bytes differ in their answer");
        if (rf == 1 && memcmp(a, b, la) != 0) stop("the file and the bytes give other pixels");
    }
#endif
    done[ra]++;
    free(a); free(b);
    return 0;
}

// ---- the mutator ----
static uint64_t seed = 88172645463325252ull;
static uint32_t rnd(void) { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; return (uint32_t)(seed >> 16); }
#ifdef FUZZ_MAIN
static size_t LLVMFuzzerMutate(uint8_t *d, size_t n, size_t max) {
    for (int k = 1 + (int)(rnd() % 4); k > 0 && n; k--) {
        size_t at = rnd() % n;
        switch (rnd() % 6) {
        case 0: d[at] ^= (uint8_t)(1 << rnd() % 8); break;
        case 1: d[at] = (uint8_t)rnd(); break;
        case 2: d[at] = rnd() % 2 ? 255 : 0; break;
        case 3: { size_t len = 1 + rnd() % 16; if (at + len < n) { memmove(d + at, d + at + len, n - at - len); n -= len; } break; }
        case 4: { size_t len = 1 + rnd() % 16; if (n + len <= max) { memmove(d + at + len, d + at, n - at); n += len; } break; }
        default: if (rnd() % 8 == 0) n = at + 1;
        }
    }
    return n;
}
#else
size_t LLVMFuzzerMutate(uint8_t *d, size_t n, size_t max);
#endif
static int be16(const uint8_t *p) { return p[0] << 8 | p[1]; }
static size_t mutate_jpeg(uint8_t *d, size_t n, size_t max) {
    size_t at[64], i = 2, len[64];
    int k = 0;
    while (i + 4 <= n && d[i] == 0xFF && k < 64) {
        at[k] = i; len[k] = 2 + (size_t)be16(d + i + 2);
        if (i + len[k] > n) break;
        i += len[k++];
        if (d[at[k - 1] + 1] == 0xDA) break;
    }
    if (!k) return LLVMFuzzerMutate(d, n, max);
    size_t scan = i;
    static const uint16_t dims[] = { 0, 1, 2, 7, 8, 9, 15, 16, 17, 31, 33, 64, 255, 257, 4096, 23170, 32768, 46341, 65535 };
    int s = (int)(rnd() % (unsigned)k);
    switch (rnd() % 10) {
    case 0: case 1: case 2:  // the frame: size, sampling, tables, number of components, kind
        for (s = 0; s < k && (d[at[s] + 1] < 0xC0 || d[at[s] + 1] > 0xC2); s++) {}
        if (s == k || len[s] < 11) break;
        {
            uint8_t *f = d + at[s];
            int comps = f[9], c = comps ? (int)(rnd() % (unsigned)comps) : 0;
            switch (rnd() % 6) {
            case 0: { int v = rnd() % 3 ? (int)(1 + rnd() % 300) : dims[rnd() % 19]; int o = rnd() % 2 ? 5 : 7; f[o] = (uint8_t)(v >> 8); f[o + 1] = (uint8_t)v; break; }
            case 1: case 2: if ((size_t)(12 + c * 3) < len[s]) f[11 + c * 3] = (uint8_t)((1 + rnd() % 4) << 4 | (1 + rnd() % 4)); break;
            case 3: if ((size_t)(12 + c * 3) < len[s]) f[12 + c * 3] = (uint8_t)(rnd() % 5); break;
            case 4: f[1] = (uint8_t)(0xC0 + rnd() % 3); break;
            default: f[9] = (uint8_t)(rnd() % 5);
            }
        }
        return n;
    case 3:  // a restart interval
        if (n + 6 <= max) {
            memmove(d + at[k - 1] + 6, d + at[k - 1], n - at[k - 1]);
            uint8_t *r = d + at[k - 1];
            r[0] = 0xFF; r[1] = 0xDD; r[2] = 0; r[3] = 4; r[4] = rnd() % 8 ? 0 : (uint8_t)rnd(); r[5] = (uint8_t)(rnd() % 12);
            return n + 6;
        }
        break;
    case 4:  // a marker in the data
        if (scan + 2 < n) { size_t p = scan + rnd() % (n - scan - 1); d[p] = 0xFF; d[p + 1] = rnd() % 4 ? (uint8_t)(0xD0 + rnd() % 8) : (uint8_t)rnd(); return n; }
        break;
    case 5:  // cut off in the data
        if (rnd() % 2) return scan + rnd() % (n - scan + 1);
        // numbers too large for a block, close to the end
        for (int j = 0; j < k; j++) {
            uint8_t *t = d + at[j];
            if (t[1] == 0xDB && len[j] > 5) t[5] = 255;
            if (t[1] == 0xC4 && len[j] > 21 && t[4] < 16) t[21 + rnd() % (len[j] - 21)] = (uint8_t)(10 + rnd() % 6);
        }
        if (scan + 40 < n) n = scan + 1 + rnd() % 40;
        // long codes are mostly ones, and no byte is 255: that would be a marker
        for (size_t i = scan; i < n; i++) d[i] = rnd() % 3 ? (uint8_t)~(1 << rnd() % 8) : (uint8_t)rnd();
        return n;
    case 6: {  // inside one segment: a Huffman or quantisation table, the scan header
        for (int t = 0; t < 8 && d[at[s] + 1] != 0xC4; t++) s = (int)(rnd() % (unsigned)k);
        if (len[s] > 4) for (int t = 1 + (int)(rnd() % 3); t; t--) d[at[s] + 4 + rnd() % (rnd() % 2 && len[s] > 21 ? 17 : len[s] - 4)] = rnd() % 2 ? (uint8_t)(rnd() % 20) : (uint8_t)rnd();
        return n;
    }
    case 7:  // a segment twice, or left out
        if (rnd() % 2 && n + len[s] <= max) { memmove(d + at[s] + len[s], d + at[s], n - at[s]); return n + len[s]; }
        memmove(d + at[s], d + at[s] + len[s], n - at[s] - len[s]);
        return n - len[s];
    case 8: {  // another Huffman table, often one that uses every code or one too many
        uint8_t t[21 + 256] = { 0xFF, 0xC4 };
        int room = 1, sum = 0, full = rnd() % 4;
        t[4] = (uint8_t)((rnd() % 2) << 4 | rnd() % 2);
        for (int l = 1; l <= 16; l++) {
            room *= 2;
            int c = rnd() % 4 == 0 || l == 16 ? room : (int)(rnd() % (unsigned)(room + 1)) / 2;
            if (!full && rnd() % 8 == 0) c++;
            if (c > 255 || sum + c > 256) c = 256 - sum > 255 ? 255 : 256 - sum;
            t[4 + l] = (uint8_t)c; sum += c;
            if ((room -= c) <= 0) break;
        }
        for (int i = 0; i < sum; i++) t[21 + i] = rnd() % 8 ? (uint8_t)((t[4] >> 4 ? rnd() % 16 << 4 : 0) | rnd() % 12) : (uint8_t)rnd();
        size_t m = 21 + (size_t)sum;
        t[2] = (uint8_t)((m - 2) >> 8); t[3] = (uint8_t)(m - 2);
        if (n + m > max) break;
        memmove(d + at[k - 1] + m, d + at[k - 1], n - at[k - 1]);
        memcpy(d + at[k - 1], t, m);
        return n + m;
    }
    default: if (scan < n) return scan + LLVMFuzzerMutate(d + scan, n - scan, max - scan);
    }
    return LLVMFuzzerMutate(d, n, max);
}
static void put32(uint8_t *p, uint32_t v) { p[0] = (uint8_t)(v >> 24); p[1] = (uint8_t)(v >> 16); p[2] = (uint8_t)(v >> 8); p[3] = (uint8_t)v; }
static size_t chunk(uint8_t *to, const char *type, const uint8_t *p, size_t n) { put32(to, (uint32_t)n); memcpy(to + 4, type, 4); if (n) memcpy(to + 8, p, n); put32(to + 8 + n, 0); return n + 12; }
static size_t mutate_png(uint8_t *d, size_t n, size_t max) {
    if (n < 45 || rnd() % 4 == 0) return LLVMFuzzerMutate(d, n, max);
    if (rnd() % 8 == 0) return 33 + rnd() % (n - 32);  // cut off
    static uint8_t z[1 << 20], raw[1 << 20], keep_[1 << 16], out[1 << 21];
    size_t zn = 0, kn = 0;
    for (size_t i = 33; i + 12 <= n;) {
        size_t k = fdg_png_rd32(d + i);
        if (k > n - i - 12) break;
        if (memcmp(d + i + 4, "IDAT", 4) == 0) { if (zn + k <= sizeof z) { memcpy(z + zn, d + i + 8, k); zn += k; } }
        else if (memcmp(d + i + 4, "IEND", 4) != 0 && kn + k + 12 <= sizeof keep_) { memcpy(keep_ + kn, d + i, k + 12); kn += k + 12; }
        i += k + 12;
    }
    z_stream s;
    memset(&s, 0, sizeof s);
    if (inflateInit(&s) != Z_OK) return n;
    s.next_in = z; s.avail_in = (unsigned)zn; s.next_out = raw; s.avail_out = sizeof raw;
    inflate(&s, Z_FINISH);
    size_t rn = sizeof raw - s.avail_out;
    inflateEnd(&s);
    uint8_t head[33];
    memcpy(head, d, 33);
    static const uint32_t dims[] = { 0, 1, 2, 3, 8, 9, 65535, 65536, 1u << 24, (1u << 24) + 1, 23170, 0x7fffffff, 0xffffffff, 0x40000000, 0x40000001 };
    switch (rnd() % 8) {
    case 0: put32(head + (rnd() % 2 ? 16 : 20), rnd() % 4 ? 1 + rnd() % 200 : dims[rnd() % 15]); break;
    case 1: head[25] = (uint8_t)(rnd() % 7); break;
    case 2: head[24] = (uint8_t)(1 << rnd() % 5); break;
    case 3: head[28] = (uint8_t)(rnd() % 2); break;
    case 4: {  // filters
        static const int per[7] = { 1, 0, 3, 1, 2, 0, 4 };
        size_t row = (size_t)fdg_png_rd32(d + 16) * (d[25] < 7 ? per[d[25]] : 0) + 1;
        if (row > 1 && row < sizeof raw) for (size_t i = 0; i < rn; i += row) raw[i] = (uint8_t)(rnd() % (rnd() % 64 ? 5 : 8));
        break;
    }
    case 5: {  // a palette or a transparent colour, before or after the rest
        uint8_t p[768];
        for (int i = 0; i < 768; i++) p[i] = (uint8_t)rnd();
        size_t k = rnd() % 2 ? 3 * (1 + rnd() % 256) : 0;
        if (kn + 800 < sizeof keep_) kn += k ? chunk(keep_ + kn, "PLTE", p, k) : chunk(keep_ + kn, "tRNS", p, rnd() % 2 ? 6 : rnd() % 257);
        break;
    }
    default: if (rn) rn = LLVMFuzzerMutate(raw, rn, rn + 64 < sizeof raw ? rn + 64 : rn);
    }
    uLongf cn = sizeof z;
    if (compress2(z, &cn, raw, rn, (int)(rnd() % 3) * 3) != Z_OK) return n;
    if (cn + kn + 64 > sizeof out / 2) return n;
    size_t o = 33, late = rnd() % 8 == 0;
    memcpy(out, head, 33);
    if (!late) { memcpy(out + o, keep_, kn); o += kn; }
    size_t step = rnd() % 2 ? cn : 1 + rnd() % 400;
    if (step < cn / 1000 + 1) step = cn / 1000 + 1;
    for (size_t i = 0; i < cn; i += step) {
        o += chunk(out + o, "IDAT", z + i, cn - i < step ? cn - i : step);
        if (late) { memcpy(out + o, keep_, kn); o += kn; late = 0; }
    }
    o += chunk(out + o, "IEND", 0, 0);
    if (o > max) return n;
    memcpy(d, out, o);
    return o;
}
size_t LLVMFuzzerCustomMutator(uint8_t *d, size_t n, size_t max, unsigned s) {
    seed ^= (uint64_t)s * 0x9E3779B97F4A7C15ull;
    if (!seed) seed = 1;
    if (n < 4 || n > max) return LLVMFuzzerMutate(d, n, max);
    if (rnd() % 8 == 0) return LLVMFuzzerMutate(d, n, max);
    return d[0] == 0xFF ? mutate_jpeg(d, n, max) : mutate_png(d, n, max);
}

#ifdef FUZZ_MAIN
// image_fuzz SECONDS SEED [FILE...]: pictures of its own (and the files), changed 1 to 6 times
int main(int argc, char **argv) {
    // A one-bit white pixel with an empty first IDAT. One-bit PNGs go through stb.
    static const uint8_t empty_first[] = {
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82,
        0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 0, 0, 55, 110, 249,
        36, 0, 0, 0, 0, 73, 68, 65, 84, 53, 175, 6, 30, 0, 0, 0,
        10, 73, 68, 65, 84, 120, 156, 99, 104, 0, 0, 0, 130, 0, 129, 119,
        205, 114, 182, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    };
    unsigned char *pixel;
    size_t bytes = 0;
    given = empty_first; given_n = sizeof empty_first;
    if (decode(given, given_n, 0, &pixel, &bytes) != 2 || bytes != 4 || memcmp(pixel, "\xff\xff\xff\xff", 4))
        stop("empty first IDAT");
    free(pixel);
    double limit = argc > 1 ? atof(argv[1]) : 10;
    seed ^= argc > 2 ? strtoull(argv[2], 0, 10) * 0x9E3779B97F4A7C15ull : 0;
    static uint8_t in[200][1 << 16], d[1 << 18];
    size_t len[200] = { 0 }, k = 0;
    for (int i = 0; i < 60; i++) {
        int w = 1 + (int)(rnd() % 70), h = 1 + (int)(rnd() % 40);
        uint8_t *px = malloc((size_t)w * h * 4);
        for (int j = 0; j < w * h * 4; j++) px[j] = i % 3 ? (uint8_t)(j * i + (rnd() % 4 ? 0 : rnd())) : (uint8_t)rnd();
        if (i % 2) for (int j = 3; j < w * h * 4; j += 4) px[j] = 255;
        int64_t n = 0;
        uint8_t *e = i % 4 < 2 ? fdg_jpeg_encode(px, w, h, 1 + (int)(rnd() % 100), &n) : fdg_png_encode(px, w, h, &n);
        if (e && n <= 1 << 16) { memcpy(in[k], e, (size_t)n); len[k++] = (size_t)n; }
        free(e); free(px);
    }
    // found once: the last number of the data is too large for its block. What it does depends on where the data ends.
    static const char found[] =
        "ffd8ffe000104a46494600010100000100010000ffdb0084003525282f2821352f2b2f3c39353f50855750494950a3757b6185c1aacb"
        "c8beaabab7d5f0ffffd5e2ffe6b7baffffffffffffffffffceffffffffffffffffffff01393c3c5046509d57579dffdcbadcffffffff"
        "ffffffffffffffffffffffffffffffffffff68ffffffffffffffffffffffffffffffffffffffffffffffffffffffffc0001108000c00"
        "1703012200021101031101ffc401a20000010501010101010100000000000000000102030405060708090a0b10000201030302040305"
        "0504040000017d01020300041105122131410613516107227114328195a1082342b1c11552d1f02433627282090a161718191a252627"
        "28292a3435363738393a434445464748494a535455565758595a636465666768696a737475767778797a838485868788898a92939495"
        "969798999aa2a3a4a5a6a7a8a9aab2b3b4b5b6b7b8b9bac2c3c4c5c6c7c8c9cad2d3d4d5d6d7d8d9dae1e2e3e4e5e6e7e8e9eaf1f2f3"
        "f4f5f6f7f8f9fa0100030101010101010101010000000000000102030405060708090a0b110002010204040304070504040001027700"
        "0102031104052131061241510761711322328108144291a1b1c109233352f0156272d10a162434e125f11718191a262728292a353637"
        "38393a434445464748494a535455565758595a636465666768696a737475767778797a82838485868788898a92939495969798999aa2"
        "a3a4a5a6a7a8a9aab2b3b4b5b6b7b8b9bac2c3c4c5c6c7c8c9cad2d3d4d5d6d7d8d9dae2e3e4e5e6e7e8e9eaf2f3f4f5f6f7f8f9faff"
        "c4001511020000000000000000000000000000004337ffda000c03010002110311003f0066d1d3e4209fee353fae0d7e6627d7fc2aae"
        "6802c7cc4f08e3d828e3f50ffdd97fef";
    for (size_t i = 0; i + 1 < sizeof found; i += 2) { unsigned v = 0; sscanf(found + i, "%2x", &v); in[k][len[k]++] = (uint8_t)v; }
    k++;
    for (int i = 3; i < argc && k < 200; i++) {
        FILE *f = fopen(argv[i], "rb");
        size_t n = f ? fread(in[k], 1, 1 << 16, f) : 0;
        if (f) fclose(f);
        if (n) len[k++] = n;
    }
    for (size_t i = 0; i < k; i++) LLVMFuzzerTestOneInput(in[i], len[i]);
    if (done[2] < 50) stop("whole pictures are not read");
    time_t end = time(0) + (time_t)limit;
    long runs = 0;
    while (time(0) < end) {
        size_t i = rnd() % k, n = len[i];
        memcpy(d, in[i], n);
        for (int t = 1 + (int)(rnd() % 6); t > 0; t--) n = LLVMFuzzerCustomMutator(d, n, sizeof d, rnd());
        LLVMFuzzerTestOneInput(d, n);
        runs++;
    }
    printf("fuzz image: %ld files, %ld pictures, %ld broken, %ld refused\n", runs, done[2], done[1], done[0]);
    return 0;
}
#endif
