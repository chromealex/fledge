// SHA-256 and BLAKE2b of 64 MB, four times; prints the hashes. libsodium, as the Fledge module.
// pkg: libsodium
#include <sodium.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/data.bin", argv[1]);
    FILE *f = fopen(path, "rb");
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    unsigned char *data = malloc(n);
    fread(data, 1, n, f);
    fclose(f);
    unsigned char a[32], b[32];
    for (int i = 0; i < 4; i++) {
        crypto_hash_sha256(a, data, n);
        crypto_generichash(b, 32, data, n, NULL, 0);
    }
    char ha[65], hb[65];
    printf("%s\n%s\n", sodium_bin2hex(ha, 65, a, 32), sodium_bin2hex(hb, 65, b, 32));
    return 0;
}
