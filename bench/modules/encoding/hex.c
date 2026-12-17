// Hex of 32 MB and back; prints the length of the text and whether the bytes came back.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int digit(char c) {
    return c >= '0' && c <= '9' ? c - '0' : (c | 32) >= 'a' && (c | 32) <= 'f' ? (c | 32) - 'a' + 10 : -1;
}

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/data.bin", argc > 1 ? argv[1] : ".");
    FILE *f = fopen(path, "rb");
    fseek(f, 0, SEEK_END);
    size_t n = (size_t)ftell(f);
    rewind(f);
    uint8_t *data = malloc(n), *back = malloc(n);
    fread(data, 1, n, f);
    fclose(f);
    char *text = malloc(2 * n);
    for (size_t i = 0; i < n; i++) {
        text[2 * i] = "0123456789abcdef"[data[i] >> 4];
        text[2 * i + 1] = "0123456789abcdef"[data[i] & 15];
    }
    int ok = 1;
    for (size_t i = 0; i < n; i++) {
        int a = digit(text[2 * i]), b = digit(text[2 * i + 1]);
        if (a < 0 || b < 0) { ok = 0; break; }
        back[i] = (uint8_t)(a << 4 | b);
    }
    printf("%zu\n%s\n", 2 * n, ok && !memcmp(back, data, n) ? "true" : "false");
    return 0;
}
