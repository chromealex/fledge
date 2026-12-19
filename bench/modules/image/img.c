// image workloads in C with stb_image and stb_image_write (vendor/stb); see img.fdg. stb has no resize here
// (stb_image_resize2 is not vendored), so `resize` is left out.
#define STB_IMAGE_IMPLEMENTATION
#define STB_IMAGE_WRITE_IMPLEMENTATION
#include "stb/stb_image.h"
#include "stb/stb_image_write.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { unsigned char *p; size_t len, cap; } buf;
static void put(void *ctx, void *data, int n) {
    buf *b = ctx;
    if (b->len + n > b->cap) { b->cap = (b->len + n) * 2; b->p = realloc(b->p, b->cap); }
    memcpy(b->p + b->len, data, n);
    b->len += n;
}

int main(int argc, char **argv) {
    char path[4096];
    int w, h, c;
    const char *work = argv[1];
    snprintf(path, sizeof path, "%s/%s", argv[2], strcmp(work, "png-read") == 0 ? "big.png" : "big.jpg");
    unsigned char *px = stbi_load(path, &w, &h, &c, 4);
    if (!px) { fprintf(stderr, "%s: %s\n", path, stbi_failure_reason()); return 1; }
    buf b = {0};
    if (strcmp(work, "png-write") == 0) {
        stbi_write_png_to_func(put, &b, w, h, 4, px, w * 4);
        printf("%s\n", b.len > 0 ? "true" : "false");
    } else if (strcmp(work, "jpeg-write") == 0) {
        stbi_write_jpg_to_func(put, &b, w, h, 4, px, 91);
        printf("%s\n", b.len > 0 ? "true" : "false");
    } else {
        printf("%dx%d\n", w, h);
    }
    return 0;
}
