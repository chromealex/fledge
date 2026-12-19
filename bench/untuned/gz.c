// See gz.fdg. zlib, one call per text with buffers of the size needed.
// cflags: -lz
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <zlib.h>

static unsigned char *load(const char *path, size_t *n) {
    FILE *f = fopen(path, "rb");
    if (!f) exit(2);
    fseek(f, 0, SEEK_END);
    *n = ftell(f);
    fseek(f, 0, SEEK_SET);
    unsigned char *p = malloc(*n + 1);
    if (fread(p, 1, *n, f) != *n) exit(2);
    fclose(f);
    return p;
}
static unsigned char *pack(unsigned char *d, size_t n, size_t *out) {
    z_stream z = {0};
    deflateInit2(&z, 6, Z_DEFLATED, 31, 8, Z_DEFAULT_STRATEGY);
    size_t cap = deflateBound(&z, n);
    unsigned char *p = malloc(cap);
    z.next_in = d; z.avail_in = n; z.next_out = p; z.avail_out = cap;
    if (deflate(&z, Z_FINISH) != Z_STREAM_END) exit(3);
    *out = z.total_out;
    deflateEnd(&z);
    return p;
}
static unsigned char *unpack(unsigned char *d, size_t n, size_t *out) {
    z_stream z = {0};
    inflateInit2(&z, 47);
    size_t cap = n * 4 + 256;
    unsigned char *p = malloc(cap);
    z.next_in = d; z.avail_in = n;
    int r;
    do {
        if (z.total_out == cap) p = realloc(p, cap *= 2);
        z.next_out = p + z.total_out; z.avail_out = cap - z.total_out;
        r = inflate(&z, Z_NO_FLUSH);
    } while (r == Z_OK);
    if (r != Z_STREAM_END) exit(3);
    *out = z.total_out;
    inflateEnd(&z);
    return p;
}
int main(int argc, char **argv) {
    size_t n, out = 0;
    unsigned char *d = load(argv[2], &n);
    if (!strcmp(argv[1], "save")) {
        unsigned char *p = pack(d, n, &out);
        FILE *f = fopen(argv[3], "wb");
        fwrite(p, 1, out, f);
        return fclose(f);
    }
    for (int i = atoi(argv[3]); i > 0; i--) free(!strcmp(argv[1], "pack") ? pack(d, n, &out) : unpack(d, n, &out));
    printf("%zu\n", out);
    return 0;
}
