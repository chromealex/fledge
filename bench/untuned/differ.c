// differ A: whether every pixel is opaque ("opaque" or "alpha").
// differ A B: how far the pixels of two pictures are apart: "same", or the PSNR in dB of their RGB values.
#define STB_IMAGE_IMPLEMENTATION
#include "stb/stb_image.h"
#include <math.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    int w, h, c, w2, h2;
    if (argc == 2) {
        unsigned char *p = stbi_load(argv[1], &w, &h, &c, 4);
        if (!p) return 1;
        for (size_t i = 3; i < (size_t)w * h * 4; i += 4) if (p[i] != 255) return puts("alpha"), 0;
        return puts("opaque"), 0;
    }
    unsigned char *a = stbi_load(argv[1], &w, &h, &c, 4), *b = stbi_load(argv[2], &w2, &h2, &c, 4);
    if (!a || !b || w != w2 || h != h2) return puts("another size, or no picture"), 1;
    size_t n = (size_t)w * h * 4;
    if (!memcmp(a, b, n)) return puts("same"), 0;
    double sum = 0;
    for (size_t i = 0; i < n; i++) if (i % 4 < 3) sum += (a[i] - b[i]) * (a[i] - b[i]);
    if (sum == 0) return puts("other alpha"), 0;
    printf("%.1f\n", 10 * log10(255.0 * 255.0 * (n / 4 * 3) / sum));
    return 0;
}
