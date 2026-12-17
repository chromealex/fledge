// gzip of a 32 MB log and back; prints the size and whether the text came back. zlib, as the Fledge module.
// cflags: -lz
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <zlib.h>

static unsigned char *load(const char *dir, const char *name, long *n) {
    char path[4096];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    fseek(f, 0, SEEK_END);
    *n = ftell(f);
    fseek(f, 0, SEEK_SET);
    unsigned char *p = malloc(*n);
    fread(p, 1, *n, f);
    fclose(f);
    return p;
}

int main(int argc, char **argv) {
    long n;
    unsigned char *text = load(argv[1], "log.txt", &n);
    z_stream z = {0};
    deflateInit2(&z, 6, Z_DEFLATED, 31, 8, Z_DEFAULT_STRATEGY);
    uLong cap = deflateBound(&z, n);
    unsigned char *packed = malloc(cap);
    z.next_in = text; z.avail_in = n; z.next_out = packed; z.avail_out = cap;
    deflate(&z, Z_FINISH);
    long pn = z.total_out;
    deflateEnd(&z);
    z_stream u = {0};
    inflateInit2(&u, 47);
    unsigned char *back = malloc(n);
    u.next_in = packed; u.avail_in = pn; u.next_out = back; u.avail_out = n;
    int r = inflate(&u, Z_FINISH);
    long bn = u.total_out;
    inflateEnd(&u);
    printf("%ld\n%s\n", bn, r == Z_STREAM_END && bn == n && memcmp(back, text, n) == 0 ? "true" : "false");
    return 0;
}
