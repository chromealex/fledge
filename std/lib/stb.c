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
#include "stb/stb_image.h"
#include "stb/stb_image_write.h"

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
// Decodes row j of MCUs into the ring: 1 when done, 2 when the data ended early (the rest is grey), 0 on an error.
static int fdg_jpeg_decode_row(stbi__jpeg *z, int j) {
    STBI_SIMD_ALIGN(short, data[64]);
    for (int i = 0; i < z->img_mcu_x; ++i) {
        for (int k = 0; k < z->scan_n; ++k) {
            int n = z->order[k], ha = z->img_comp[n].ha, rows = z->img_comp[n].v * 8;
            stbi_uc *base = z->img_comp[n].data + (size_t)z->img_comp[n].w2 * rows * (j % FDG_JPEG_RING);
            for (int y = 0; y < z->img_comp[n].v; ++y)
                for (int x = 0; x < z->img_comp[n].h; ++x) {
                    if (!stbi__jpeg_decode_block(z, data, z->huff_dc + z->img_comp[n].hd, z->huff_ac + ha, z->fast_ac[ha], n, z->dequant[z->img_comp[n].tq])) return 0;
                    z->idct_block_kernel(base + (size_t)z->img_comp[n].w2 * y * 8 + (i * z->img_comp[n].h + x) * 8, z->img_comp[n].w2, data);
                }
        }
        if (--z->todo <= 0) {
            if (z->code_bits < 24) stbi__grow_buffer_unsafe(z);
            if (!STBI__RESTART(z->marker)) {  // stb leaves the rest of the picture unset
                fdg_jpeg_grey(z, j, i + 1);
                return 2;
            }
            stbi__jpeg_reset(z);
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
                    int got = fdg_jpeg_decode_row(z, decoded);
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
