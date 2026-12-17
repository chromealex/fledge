// XChaCha20-Poly1305: 64 MB encrypted and decrypted in pieces of 1 MB; prints the bytes that came back.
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
    crypto_aead_xchacha20poly1305_ietf_keygen(key);
    const long piece = 1 << 20;
    unsigned char *box = malloc(24 + piece + 16), *out = malloc(piece);
    long back = 0;
    for (long at = 0; at < n; at += piece) {
        long m = n - at < piece ? n - at : piece;
        randombytes_buf(box, 24);
        crypto_aead_xchacha20poly1305_ietf_encrypt(box + 24, NULL, data + at, m, NULL, 0, NULL, box, key);
        unsigned long long got;
        if (crypto_aead_xchacha20poly1305_ietf_decrypt(out, &got, NULL, box + 24, m + 16, NULL, 0, box, key) == 0 &&
            got == (unsigned long long)m && memcmp(out, data + at, m) == 0)
            back += m;
    }
    printf("%ld\n", back);
    return 0;
}
