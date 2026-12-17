// stb's own zlib compressor, for PNG files when the system has no zlib (see std/lib/stb.c).
#define STB_IMAGE_WRITE_IMPLEMENTATION
#define STB_IMAGE_WRITE_STATIC
#include "stb/stb_image_write.h"

unsigned char *fdg_stb_deflate(unsigned char *data, int len, int *out_len, int quality) {
    return stbi_zlib_compress(data, len, out_len, quality);
}
