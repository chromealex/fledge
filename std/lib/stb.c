// The vendored stb libraries (vendor/stb, public domain or MIT) for the standard module `image`.
// Part of the runtime library only; std/image.c declares the few functions it calls.
// PNG files are compressed by the system's zlib when there is one (loaded with dlopen; it is part of macOS and
// of every Linux) at level 2: twice as fast as stb's own compressor and a third smaller, 2% larger than level 6
// and 2.5 times as fast. Without zlib stb's own compressor is used (std/lib/stb_zlib.c).
#include <stdlib.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#define dlopen(name, mode) ((void *)LoadLibraryA(name))
#define dlsym(lib, name) ((void *)GetProcAddress((HMODULE)(lib), name))
#else
#include <dlfcn.h>
#endif

unsigned char *fdg_stb_deflate(unsigned char *data, int len, int *out_len, int quality);

typedef unsigned long fdg_zlib_size;
static int (*fdg_compress2)(unsigned char *, fdg_zlib_size *, const unsigned char *, fdg_zlib_size, int);
static fdg_zlib_size (*fdg_compress_bound)(fdg_zlib_size);

static unsigned char *fdg_zlib(unsigned char *data, int len, int *out_len, int quality) {
    static int tried = 0;
    (void)quality;
    if (!tried) {
        const char *names[] = { "libz.1.dylib", "/usr/lib/libz.1.dylib", "libz.so.1", "libz.so", "libz.dylib", "zlib1.dll" };
        for (size_t i = 0; i < sizeof names / sizeof *names && !fdg_compress2; i++) {
            void *z = dlopen(names[i], RTLD_NOW | RTLD_LOCAL);
            if (z) {
                *(void **)&fdg_compress2 = dlsym(z, "compress2");
                *(void **)&fdg_compress_bound = dlsym(z, "compressBound");
                if (!fdg_compress_bound) fdg_compress2 = 0;
            }
        }
        tried = 1;
    }
    if (fdg_compress2) {
        fdg_zlib_size n = fdg_compress_bound((fdg_zlib_size)len);
        unsigned char *out = malloc(n);
        if (out && fdg_compress2(out, &n, data, (fdg_zlib_size)len, 2) == 0) {
            *out_len = (int)n;
            return out;
        }
        free(out);
    }
    return fdg_stb_deflate(data, len, out_len, quality);
}

#define STB_IMAGE_IMPLEMENTATION
#define STB_IMAGE_WRITE_IMPLEMENTATION
#define STBI_FAILURE_USERMSG
#define STBIW_ZLIB_COMPRESS fdg_zlib
#include "stb/stb_image.h"
#include "stb/stb_image_write.h"
