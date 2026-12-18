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
