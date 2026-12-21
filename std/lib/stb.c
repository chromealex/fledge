// The vendored stb libraries (vendor/stb, public domain or MIT) for the standard module `image`.
// Part of the runtime library only; std/image.c declares the few functions it calls.
// PNG files are read with the inflate of the system's zlib when there is one (loaded with dlopen; it is part of
// macOS and of every Linux): twice as fast as stb's own. Without zlib, or when zlib refuses the data, stb's own
// inflate is used. PNG files are written by std/lib/png.c, not by stb.
#include <stdlib.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#define dlopen(name, mode) ((void *)LoadLibraryA(name))
#define dlsym(lib, name) ((void *)GetProcAddress((HMODULE)(lib), name))
#else
#include <dlfcn.h>
#endif

// stb_image's vector code: SSE2 is on by itself on x86-64, NEON must be asked for
#if defined(__aarch64__) || defined(_M_ARM64)
#define STBI_NEON
#endif

// zeroed memory: stb leaves parts of a picture unset when its file ends early, and old memory must not show there
#define STBI_MALLOC(n) calloc(1, n)
#define STBI_REALLOC(p, n) realloc(p, n)
#define STBI_FREE(p) free(p)
static char *fdg_png_inflate(const char *data, int len, int guess, int *out_len, int header);
#define STBI_PNG_INFLATE fdg_png_inflate
#define STB_IMAGE_IMPLEMENTATION
#define STB_IMAGE_WRITE_IMPLEMENTATION
#define STBI_FAILURE_USERMSG
// stb itself for size (minsize): half the code of a program that reads pictures, 160 KB of it at -O3 against 79, and
// the same time to read the JPEG and PNG of bench/modules/image (0.039 and 0.091 s): the work that counts there is
// Fledge's own, below and in png.c, which stays at the optimization of the build
#if defined(__clang__)
#pragma clang attribute push (__attribute__((minsize)), apply_to = function)
#endif
#include "stb/stb_image.h"
#include "stb/stb_image_write.h"
#if defined(__clang__)
#pragma clang attribute pop
#endif

typedef unsigned long fdg_zlib_size;
static int (*fdg_uncompress)(unsigned char *, fdg_zlib_size *, const unsigned char *, fdg_zlib_size);
static int fdg_zlib_tried;

/* The image data of a PNG file (a zlib stream): `guess` is the exact size for images that are not interlaced.
   zlib needs the size up front; when it is too small (interlaced images) stb's inflate does the work. */
static char *fdg_png_inflate(const char *data, int len, int guess, int *out_len, int header) {
    if (!__atomic_load_n(&fdg_zlib_tried, __ATOMIC_ACQUIRE)) {
        const char *names[] = { "libz.1.dylib", "/usr/lib/libz.1.dylib", "libz.so.1", "libz.so", "libz.dylib", "zlib1.dll" };
        void *f = 0;
        for (size_t i = 0; i < sizeof names / sizeof *names && !f; i++) {
            void *z = dlopen(names[i], RTLD_NOW | RTLD_LOCAL);
            if (z) f = dlsym(z, "uncompress");
        }
        __atomic_store_n((void **)&fdg_uncompress, f, __ATOMIC_RELAXED);  // two threads at once find the same one
        __atomic_store_n(&fdg_zlib_tried, 1, __ATOMIC_RELEASE);
    }
    int (*uncompress)(unsigned char *, fdg_zlib_size *, const unsigned char *, fdg_zlib_size);
    *(void **)&uncompress = __atomic_load_n((void **)&fdg_uncompress, __ATOMIC_RELAXED);
    if (uncompress && header && guess > 0) {
        fdg_zlib_size n = (fdg_zlib_size)guess;
        char *out = STBI_MALLOC((size_t)guess);
        if (out && uncompress((unsigned char *)out, &n, (const unsigned char *)data, (fdg_zlib_size)len) == 0) {
            *out_len = (int)n;
            return out;
        }
        STBI_FREE(out);
    }
    return stbi_zlib_decode_malloc_guesssize_headerflag(data, len, guess, out_len, header);
}

/* JPEG straight into RGBA pixels made by the caller (w x h x 4 bytes), a row of MCUs at a time: the planes of the
   components hold three rows of MCUs, not the whole picture, and no second copy of the pixels is made. For
   baseline files whose first scan has every component (nearly all photos), grey or YCbCr/RGB. The loops over MCUs
   and over rows follow stbi__parse_entropy_coded_data and load_jpeg_image of stb_image. Returns 1 when
   done, 0 on a broken file (stbi_failure_reason says why), -1 when the file needs stb's whole decoder. */
#define FDG_JPEG_RING 3
// Row j of MCUs from MCU `from` on becomes grey: no old contents of memory may show in a broken picture.
static void fdg_jpeg_grey(stbi__jpeg *z, int j, int from) {
    for (int k = 0; k < z->s->img_n; ++k) {
        int rows = z->img_comp[k].v * 8, x = from * z->img_comp[k].h * 8, w2 = z->img_comp[k].w2;
        stbi_uc *base = z->img_comp[k].data + (size_t)w2 * rows * (j % FDG_JPEG_RING);
        for (int y = 0; y < rows; ++y) memset(base + (size_t)w2 * y + x, 128, (size_t)(w2 - x));
    }
}
/* The coded data of a scan, instead of stb's bits: a buffer of 64 bits that takes 8 bytes at a time, and tables that
   give a code and the number after it in one look. The next bit is the highest of `bits`; n of them count, and
   those below are the coming ones too, or 0. After a marker or the end of the data come zeros, as in stb; the
   blocks after that one are grey up to the next restart marker, as in libjpeg. */
#define FDG_JPEG_LOOK 10
// The fuzzer marks the part of the file buffer that holds no data, so that ASan sees a read of it.
#ifndef FDG_JPEG_GUARD
#define FDG_JPEG_GUARD(p, n)
#define FDG_JPEG_UNGUARD(p, n)
#endif
#ifndef FDG_JPEG_BUF  // the fuzzer has a small one, so that it ends at many places
#define FDG_JPEG_BUF (1 << 16)
#endif
typedef uint32_t fdg_jpeg_look[1 << FDG_JPEG_LOOK];  // with its length in the type, so that UBSan checks an index
typedef struct {
    uint64_t bits;
    int n, marker;
    int pad;  // of the n bits, the last ones that are made up: the data has ended
    const stbi_uc *p, *end;
    stbi__context *s;
    stbi_uc *buf;  // of a file
    fdg_jpeg_look dc[4], ac[4];
} fdg_jpeg_bits;
// An entry: bits to take, 1 << 7 when the number follows that code (its length in bits 12 to 15), zeros before it
// in bits 8 to 11, the number from bit 16 on. 0: look at the longer codes.
#define FDG_JPEG_CODE (1 << 7)
static int fdg_jpeg_number(uint64_t bits, int len) {  // the number of len bits (1 to 15) at the top of bits
    int v = (int)(bits >> (64 - len));
    return v < 1 << (len - 1) ? v - (1 << len) + 1 : v;
}
static void fdg_jpeg_table(fdg_jpeg_look *t, const stbi__huffman *h, int ac) {
    memset(*t, 0, sizeof *t);
    for (int i = 0; i < 256 && h->size[i] && h->size[i] <= FDG_JPEG_LOOK; i++) {
        int len = h->size[i], size = h->values[i] & 15, first = h->code[i] << (FDG_JPEG_LOOK - len);
        uint32_t run = ac ? (uint32_t)(h->values[i] >> 4) : 0;
        if (!ac && h->values[i] > 15) continue;  // an error, found by fdg_jpeg_code
        int end = first + (1 << (FDG_JPEG_LOOK - len));
        if (end > 1 << FDG_JPEG_LOOK) return;  // stbi__build_huffman refuses such codes before
        for (int c = first; c < end; c++)
            if (size && len + size <= FDG_JPEG_LOOK)
                (*t)[c] = (uint32_t)(len + size) | run << 8 | (uint32_t)fdg_jpeg_number((uint64_t)c << (64 - FDG_JPEG_LOOK + len), size) << 16;
            else (*t)[c] = (uint32_t)len | FDG_JPEG_CODE | run << 8 | (uint32_t)size << 12;
    }
}
// std/lib/jpeg.c: the tables of JPEG's Annex K, for brightness (l) and colour (c)
extern const stbi_uc fdg_j_dcl_n[16], fdg_j_dcc_n[16], fdg_j_dc_v[12], fdg_j_acl_n[16], fdg_j_acl_v[162], fdg_j_acc_n[16], fdg_j_acc_v[162];
/* A Huffman table the file leaves out: frames of Motion JPEG do, and mean the tables of Annex K, as other readers
   take them. Only tables 0 and 1 have one. 0 when there is none. */
static int fdg_jpeg_standard(stbi__huffman *h, int table, int ac) {
    if (h->maxcode[17]) return 1;  // set by stbi__build_huffman, so the file has this table
    if (table > 1) return stbi__err("no huffman table", "Corrupt JPEG");
    const stbi_uc *n = ac ? (table ? fdg_j_acc_n : fdg_j_acl_n) : table ? fdg_j_dcc_n : fdg_j_dcl_n;
    const stbi_uc *v = ac ? (table ? fdg_j_acc_v : fdg_j_acl_v) : fdg_j_dc_v;
    int count[16], all = 0;
    for (int i = 0; i < 16; i++) all += count[i] = n[i];
    memcpy(h->values, v, (size_t)all);  // 12 or 162
    return stbi__build_huffman(h, count);
}
static void fdg_jpeg_fill_slow(fdg_jpeg_bits *b) {
    while (b->n <= 56) {
        int c = 0;
        for (int second = 0;; second = 1) {
            if (b->marker != STBI__MARKER_none) { c = 0; b->pad += 8; break; }
            if (b->p == b->end) {
                if (!b->buf) { c = 0; b->pad += 8; break; }
                FDG_JPEG_UNGUARD(b->buf, FDG_JPEG_BUF);
                int got = b->s->read_from_callbacks ? b->s->io.read(b->s->io_user_data, (char *)b->buf, FDG_JPEG_BUF) : 0;
                if (got < 0) got = 0;
                FDG_JPEG_GUARD(b->buf + got, FDG_JPEG_BUF - got);
                if (got == 0) { b->buf = 0; c = 0; b->pad += 8; break; }
                b->p = b->buf; b->end = b->buf + got;
            }
            c = *b->p++;
            if (!second) { if (c != 0xff) break; }
            else if (c == 0) { c = 0xff; break; }
            else if (c != 0xff) b->marker = c;
        }
        b->bits |= (uint64_t)c << (56 - b->n);
        b->n += 8;
    }
}
// at least 56 bits
static inline void fdg_jpeg_fill(fdg_jpeg_bits *b) {
    if (b->end - b->p >= 8 && b->marker == STBI__MARKER_none) {
        uint64_t v;
        memcpy(&v, b->p, 8);
        if (!((~v - 0x0101010101010101ull) & v & 0x8080808080808080ull)) {  // no byte 0xff
            b->bits |= __builtin_bswap64(v) >> b->n;
            b->p += (63 - b->n) >> 3;
            b->n |= 56;
            return;
        }
    }
    fdg_jpeg_fill_slow(b);
}
// a code longer than the tables: its symbol, or -1
static int fdg_jpeg_code(fdg_jpeg_bits *b, const stbi__huffman *h) {
    unsigned top = (unsigned)(b->bits >> 48);
    int len = 1;
    while (len <= 16 && top >= h->maxcode[len]) len++;
    if (len > 16) return -1;
    int c = (int)(b->bits >> (64 - len)) + h->delta[len];
    if (c < 0 || c >= 256) return -1;
    b->bits <<= len; b->n -= len;
    return h->values[c];
}
// The coefficients of a block, as stbi__jpeg_decode_block: 0 on an error.
static inline int fdg_jpeg_block(stbi__jpeg *z, fdg_jpeg_bits *b, short *data, int n) {
    const stbi__uint16 *dequant = z->dequant[z->img_comp[n].tq];
    const fdg_jpeg_look *ac = &b->ac[z->img_comp[n].ha];
    if (b->n < 32) fdg_jpeg_fill(b);  // a code and its number are at most 31 bits: n never goes below 0
    uint32_t e = b->dc[z->img_comp[n].hd][b->bits >> (64 - FDG_JPEG_LOOK)];
    int diff = 0, size = 0;
    if (e && !(e & FDG_JPEG_CODE)) { b->bits <<= e & 127; b->n -= e & 127; diff = (int32_t)e >> 16; }
    else {
        if (e) { b->bits <<= e & 127; b->n -= e & 127; size = (int)(e >> 12 & 15); }
        else {
            size = fdg_jpeg_code(b, z->huff_dc + z->img_comp[n].hd);
            if (size < 0 || size > 15) return stbi__err("bad huffman code", "Corrupt JPEG");
        }
        if (size) { diff = fdg_jpeg_number(b->bits, size); b->bits <<= size; b->n -= size; }
    }
    memset(data, 0, 64 * sizeof *data);
    if (!stbi__addints_valid(z->img_comp[n].dc_pred, diff)) return stbi__err("bad delta", "Corrupt JPEG");
    int dc = z->img_comp[n].dc_pred += diff;
    if (!stbi__mul2shorts_valid(dc, dequant[0])) return stbi__err("can't merge dc and ac", "Corrupt JPEG");
    data[0] = (short)(dc * dequant[0]);
    uint64_t bits = b->bits;
    int k = 1, left = b->n;
    do {
        if (left < 32) { b->bits = bits; b->n = left; fdg_jpeg_fill(b); bits = b->bits; left = b->n; }
        e = (*ac)[bits >> (64 - FDG_JPEG_LOOK)];
        int v;
        if (e && !(e & FDG_JPEG_CODE)) {
            bits <<= e & 127; left -= e & 127;
            k += e >> 8 & 15;
            v = (int32_t)e >> 16;
        } else {
            int run;
            if (e) { bits <<= e & 127; left -= e & 127; run = (int)(e >> 8 & 15); size = (int)(e >> 12 & 15); }
            else {
                b->bits = bits; b->n = left;
                int rs = fdg_jpeg_code(b, z->huff_ac + z->img_comp[n].ha);
                if (rs < 0) return stbi__err("bad huffman code", "Corrupt JPEG");
                bits = b->bits; left = b->n;
                run = rs >> 4; size = rs & 15;
            }
            if (!size) {
                if (run != 15) break;  // the rest of the block is 0
                k += 16;
                continue;
            }
            v = fdg_jpeg_number(bits, size);
            bits <<= size; left -= size;
            k += run;
        }
        unsigned zig = stbi__jpeg_dezigzag[k++];  // 15 more entries than 64, for broken files
        data[zig] = (short)(v * dequant[zig]);
    } while (k < 64);
    b->bits = bits; b->n = left;
    return 1;
}
// Decodes row j of MCUs into the ring: 1 when done, 2 when the data ended early (the rest is grey), 0 on an error.
static int fdg_jpeg_decode_row(stbi__jpeg *z, fdg_jpeg_bits *b, int j) {
    STBI_SIMD_ALIGN(short, data[64]);
    for (int i = 0; i < z->img_mcu_x; ++i) {
        for (int k = 0; k < z->scan_n; ++k) {
            int n = z->order[k], rows = z->img_comp[n].v * 8;
            stbi_uc *base = z->img_comp[n].data + (size_t)z->img_comp[n].w2 * rows * (j % FDG_JPEG_RING);
            for (int y = 0; y < z->img_comp[n].v; ++y)
                for (int x = 0; x < z->img_comp[n].h; ++x) {
                    if (b->n < b->pad) memset(data, 0, sizeof data);
                    else if (!fdg_jpeg_block(z, b, data, n)) {
                        if (b->n <= 56) fdg_jpeg_fill_slow(b);  // the end may lie just ahead, not seen yet
                        if (!b->pad || b->n - b->pad >= 16) return 0;
                        memset(data, 0, sizeof data);  // the data ended in this block, perhaps in the middle of a code
                        b->n = -1;
                    }
                    z->idct_block_kernel(base + (size_t)z->img_comp[n].w2 * y * 8 + (i * z->img_comp[n].h + x) * 8, z->img_comp[n].w2, data);
                }
        }
        if (--z->todo <= 0) {
            if (b->n <= 56) fdg_jpeg_fill_slow(b);  // up to the marker
            if (!STBI__RESTART(b->marker)) {  // stb leaves the rest of the picture unset
                fdg_jpeg_grey(z, j, i + 1);
                return 2;
            }
            stbi__jpeg_reset(z);
            b->bits = 0; b->n = 0; b->pad = 0; b->marker = STBI__MARKER_none;
        }
    }
    return 1;
}
// lores row r of component k in the ring
static stbi_uc *fdg_jpeg_line(stbi__jpeg *z, int k, int r) {
    int rows = z->img_comp[k].v * 8;
    return z->img_comp[k].data + (size_t)z->img_comp[k].w2 * ((size_t)(r / rows % FDG_JPEG_RING) * rows + r % rows);
}
static int fdg_jpeg_stream(stbi__jpeg *z, unsigned char *out, int w, int h) {
    for (int m = 0; m < 4; m++) { z->img_comp[m].raw_data = NULL; z->img_comp[m].raw_coeff = NULL; z->img_comp[m].linebuf = NULL; }
    z->restart_interval = 0;
    stbi__context *s = z->s;
    if (!stbi__decode_jpeg_header(z, STBI__SCAN_load)) { stbi__cleanup_jpeg(z); return 0; }
    int nc = s->img_n, result = -1;
    fdg_jpeg_bits *b = NULL;
    if ((int)s->img_x != w || (int)s->img_y != h || z->progressive || (nc != 1 && nc != 3)) goto done;
    if (nc == 1 && (z->img_comp[0].h != 1 || z->img_comp[0].v != 1)) goto done;
    // the planes of the whole picture are not needed: rings of three rows of MCUs instead (never touched, so
    // stb's big blocks cost no memory, but they are given back at once)
    for (int k = 0; k < nc; k++) {
        STBI_FREE(z->img_comp[k].raw_data);
        z->img_comp[k].raw_data = stbi__malloc_mad3(z->img_comp[k].w2, z->img_comp[k].v * 8 * FDG_JPEG_RING, 1, 15);
        if (!z->img_comp[k].raw_data) { result = stbi__err("outofmem", "Out of memory"); goto done; }
        z->img_comp[k].data = (stbi_uc *)(((size_t)z->img_comp[k].raw_data + 15) & ~(size_t)15);
        z->img_comp[k].linebuf = (stbi_uc *)stbi__malloc(s->img_x + 3);
        if (!z->img_comp[k].linebuf) { result = stbi__err("outofmem", "Out of memory"); goto done; }
    }
    int m = stbi__get_marker(z);
    while (!stbi__SOS(m)) {
        if (stbi__EOI(m) || stbi__DNL(m)) goto done;
        if (!stbi__process_marker(z, m)) { result = 0; goto done; }
        m = stbi__get_marker(z);
    }
    if (!stbi__process_scan_header(z)) { result = 0; goto done; }
    if (z->scan_n != nc) goto done;
    stbi__jpeg_reset(z);
    b = (fdg_jpeg_bits *)stbi__malloc(sizeof *b + (s->read_from_callbacks ? FDG_JPEG_BUF : 0));
    if (!b) { result = stbi__err("outofmem", "Out of memory"); goto done; }
    b->bits = 0; b->n = 0; b->pad = 0; b->marker = STBI__MARKER_none;
    b->p = s->img_buffer; b->end = s->img_buffer_end; b->s = s;
    b->buf = s->read_from_callbacks ? (stbi_uc *)(b + 1) : 0;
    if (b->buf) {  // what stb has read ahead goes there too
        size_t ahead = (size_t)(b->end - b->p);  // at most the 128 bytes of stb's buffer
        memcpy(b->buf, b->p, ahead);
        b->p = b->buf; b->end = b->buf + ahead;
        FDG_JPEG_GUARD(b->buf + ahead, FDG_JPEG_BUF - ahead);
    }
    for (int k = 0; k < nc; k++) {
        if (!fdg_jpeg_standard(z->huff_dc + z->img_comp[k].hd, z->img_comp[k].hd, 0) ||
            !fdg_jpeg_standard(z->huff_ac + z->img_comp[k].ha, z->img_comp[k].ha, 1)) { result = 0; goto done; }
        fdg_jpeg_table(&b->dc[z->img_comp[k].hd], z->huff_dc + z->img_comp[k].hd, 0);
        fdg_jpeg_table(&b->ac[z->img_comp[k].ha], z->huff_ac + z->img_comp[k].ha, 1);
    }
    int is_rgb = nc == 3 && (z->rgb == 3 || (z->app14_color_transform == 0 && !z->jfif));
    stbi__resample res[3];
    int line0[3], line1[3];
    for (int k = 0; k < nc; k++) {
        stbi__resample *r = &res[k];
        r->hs = z->img_h_max / z->img_comp[k].h;
        r->vs = z->img_v_max / z->img_comp[k].v;
        r->ystep = r->vs >> 1;
        r->w_lores = (s->img_x + r->hs - 1) / r->hs;
        r->ypos = 0;
        line0[k] = line1[k] = 0;
        if (r->hs == 1 && r->vs == 1) r->resample = resample_row_1;
        else if (r->hs == 1 && r->vs == 2) r->resample = stbi__resample_row_v_2;
        else if (r->hs == 2 && r->vs == 1) r->resample = stbi__resample_row_h_2;
        else if (r->hs == 2 && r->vs == 2) r->resample = z->resample_row_hv_2_kernel;
        else r->resample = stbi__resample_row_generic;
    }
    int decoded = 0, ended = 0;
    for (int y = 0; y < h; y++) {
        // the rows of MCUs that this row of pixels reads
        for (int k = 0; k < nc; k++) {
            int need = (line0[k] > line1[k] ? line0[k] : line1[k]) / (z->img_comp[k].v * 8);
            while (decoded <= need && decoded < z->img_mcu_y) {
                if (ended) fdg_jpeg_grey(z, decoded, 0);
                else {
                    int got = fdg_jpeg_decode_row(z, b, decoded);
                    if (!got) { result = 0; goto done; }
                    ended = got == 2;
                }
                decoded++;
            }
        }
        stbi_uc *co[3];
        for (int k = 0; k < nc; k++) {
            stbi__resample *r = &res[k];
            int bot = r->ystep >= (r->vs >> 1);
            co[k] = r->resample(z->img_comp[k].linebuf, fdg_jpeg_line(z, k, bot ? line1[k] : line0[k]), fdg_jpeg_line(z, k, bot ? line0[k] : line1[k]), r->w_lores, r->hs);
            if (++r->ystep >= r->vs) {
                r->ystep = 0;
                line0[k] = line1[k];
                if (++r->ypos < z->img_comp[k].y) line1[k]++;
            }
        }
        unsigned char *o = out + (size_t)y * w * 4;
        if (nc == 3 && !is_rgb) z->YCbCr_to_RGB_kernel(o, co[0], co[1], co[2], w, 4);
        else if (nc == 3)
            for (int i = 0; i < w; i++, o += 4) { o[0] = co[0][i]; o[1] = co[1][i]; o[2] = co[2][i]; o[3] = 255; }
        else
            for (int i = 0; i < w; i++, o += 4) { o[0] = o[1] = o[2] = co[0][i]; o[3] = 255; }
    }
    result = 1;
done:
    if (b && s->read_from_callbacks) FDG_JPEG_UNGUARD((stbi_uc *)(b + 1), FDG_JPEG_BUF);
    STBI_FREE(b);
    stbi__cleanup_jpeg(z);
    return result;
}
static int fdg_jpeg_into(stbi__context *s, unsigned char *out, int w, int h) {
    stbi__jpeg *z = (stbi__jpeg *)stbi__malloc(sizeof(stbi__jpeg));
    if (!z) return stbi__err("outofmem", "Out of memory");
    memset(z, 0, sizeof *z);
    z->s = s;
    stbi__setup_jpeg(z);
    int r = fdg_jpeg_stream(z, out, w, h);
    STBI_FREE(z);
    return r;
}
int fdg_jpeg_into_file(FILE *f, unsigned char *out, int w, int h) {
    stbi__context s;
    stbi__start_file(&s, f);
    return fdg_jpeg_into(&s, out, w, h);
}
int fdg_jpeg_into_memory(const unsigned char *data, int len, unsigned char *out, int w, int h) {
    stbi__context s;
    stbi__start_mem(&s, data, len);
    return fdg_jpeg_into(&s, out, w, h);
}
