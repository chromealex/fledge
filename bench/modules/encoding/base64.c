// Base64 of 32 MB and back; prints the length of the text and whether the bytes came back.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char abc[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

static size_t encode(const uint8_t *s, size_t n, char *o) {
    size_t k = 0, i = 0;
    for (; i + 3 <= n; i += 3) {
        uint32_t v = (uint32_t)s[i] << 16 | s[i + 1] << 8 | s[i + 2];
        o[k++] = abc[v >> 18]; o[k++] = abc[v >> 12 & 63]; o[k++] = abc[v >> 6 & 63]; o[k++] = abc[v & 63];
    }
    if (i < n) {
        uint32_t v = (uint32_t)s[i] << 16 | (i + 1 < n ? s[i + 1] << 8 : 0);
        o[k++] = abc[v >> 18]; o[k++] = abc[v >> 12 & 63];
        o[k++] = i + 1 < n ? abc[v >> 6 & 63] : '=';
        o[k++] = '=';
    }
    return k;
}

static long decode(const char *s, size_t n, uint8_t *o) {
    static int8_t val[256];
    memset(val, -1, sizeof val);
    for (int i = 0; i < 64; i++) val[(uint8_t)abc[i]] = (int8_t)i;
    while (n && s[n - 1] == '=') n--;
    size_t k = 0, i = 0;
    for (; i + 4 <= n; i += 4) {
        int a = val[(uint8_t)s[i]], b = val[(uint8_t)s[i + 1]], c = val[(uint8_t)s[i + 2]], d = val[(uint8_t)s[i + 3]];
        if ((a | b | c | d) < 0) return -1;
        uint32_t v = (uint32_t)a << 18 | b << 12 | c << 6 | d;
        o[k++] = v >> 16; o[k++] = v >> 8; o[k++] = v;
    }
    uint32_t v = 0;
    for (size_t j = i; j < n; j++) {
        if (val[(uint8_t)s[j]] < 0) return -1;
        v |= (uint32_t)val[(uint8_t)s[j]] << (18 - 6 * (j - i));
    }
    if (n - i >= 2) o[k++] = v >> 16;
    if (n - i == 3) o[k++] = v >> 8;
    return (long)k;
}

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/data.bin", argc > 1 ? argv[1] : ".");
    FILE *f = fopen(path, "rb");
    fseek(f, 0, SEEK_END);
    size_t n = (size_t)ftell(f);
    rewind(f);
    uint8_t *data = malloc(n), *back = malloc(n + 3);
    fread(data, 1, n, f);
    fclose(f);
    char *text = malloc(4 * (n / 3 + 1));
    size_t m = encode(data, n, text);
    long k = decode(text, m, back);
    printf("%zu\n%s\n", m, k == (long)n && !memcmp(back, data, n) ? "true" : "false");
    return 0;
}
