// See pic.fdg. stb_image and stb_image_write as they come.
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
    int w, h, c;
    const char *mode = argv[1];
    int ch = strstr(mode, "rgb") ? 3 : 4;
    unsigned char *px = stbi_load(argv[2], &w, &h, &c, ch);
    if (!px) return 1;
    if (!strcmp(mode, "save-png") || ch == 3 && !strcmp(mode, "save-rgb")) return !stbi_write_png(argv[3], w, h, ch, px, w * ch);
    if (!strcmp(mode, "save-jpeg")) return !stbi_write_jpg(argv[3], w, h, 4, px, 91);
    int n = atoi(argv[3]);
    if (!strcmp(mode, "read")) {
        for (int i = 1; i < n; i++) { free(px); px = stbi_load(argv[2], &w, &h, &c, 4); }
        printf("%dx%d\n", w, h);
        return 0;
    }
    buf b = {0};
    for (int i = 0; i < n; i++) {
        free(b.p);
        b = (buf){0};
        if (strcmp(mode, "jpeg")) stbi_write_png_to_func(put, &b, w, h, ch, px, w * ch);
        else stbi_write_jpg_to_func(put, &b, w, h, 4, px, 91);
    }
    printf("%zu\n", b.len);
    return 0;
}
