// XChaCha20-Poly1305 (libsodium secretbox, as the Fledge module): 64 MB encrypted and decrypted in pieces of 1 MB; prints the bytes that came back.
// pkg: libsodium
#include <sodium.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (sodium_init() < 0) return 1;
    char path[4096];
    snprintf(path, sizeof path, "%s/data.bin", argv[1]);
    FILE *f = fopen(path, "rb");
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    unsigned char *data = malloc(n);
    fread(data, 1, n, f);
    fclose(f);
    unsigned char key[32];
    randombytes_buf(key, 32);
    const long piece = 1 << 20;
    unsigned char *box = malloc(24 + piece + 16), *out = malloc(piece);
    long back = 0;
    for (long at = 0; at < n; at += piece) {
        long m = n - at < piece ? n - at : piece;
        randombytes_buf(box, 24);
        crypto_secretbox_xchacha20poly1305_easy(box + 24, data + at, m, box, key);
        if (crypto_secretbox_xchacha20poly1305_open_easy(out, box + 24, m + 16, box, key) == 0 && memcmp(out, data + at, m) == 0)
            back += m;
    }
    printf("%ld\n", back);
    return 0;
}
