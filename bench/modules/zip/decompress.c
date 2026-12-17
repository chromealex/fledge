// Reads a gzip file of a 32 MB log and counts the requests with status 404.
// cflags: -lz
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <zlib.h>

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/log.txt.gz", argv[1]);
    FILE *f = fopen(path, "rb");
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    unsigned char *packed = malloc(n);
    fread(packed, 1, n, f);
    fclose(f);
    z_stream u = {0};
    inflateInit2(&u, 47);
    size_t cap = n * 4, len = 0;
    char *text = malloc(cap + 1);
    u.next_in = packed;
    u.avail_in = n;
    for (;;) {
        if (cap - len < 65536) { cap *= 2; text = realloc(text, cap + 1); }
        u.next_out = (unsigned char *)text + len;
        u.avail_out = cap - len;
        int r = inflate(&u, Z_NO_FLUSH);
        len = cap - u.avail_out;
        if (r == Z_STREAM_END) break;
        if (r != Z_OK) return 1;
    }
    inflateEnd(&u);
    text[len] = 0;
    long count = 0;
    for (char *p = strstr(text, "\" 404 "); p; p = strstr(p + 6, "\" 404 ")) count++;
    printf("%zu\n%ld\n", len, count);
    return 0;
}
