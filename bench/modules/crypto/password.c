// Argon2id (t=2, 64 MB) hashes of 8 passwords, each checked with the right and a wrong password.
// pkg: libsodium
#include <sodium.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    if (sodium_init() < 0) return 1;
    int good = 0;
    for (int i = 0; i < 8; i++) {
        char pw[64], bad[64], h[crypto_pwhash_STRBYTES];
        snprintf(pw, sizeof pw, "password number %d", i);
        snprintf(bad, sizeof bad, "%s!", pw);
        if (crypto_pwhash_argon2id_str(h, pw, strlen(pw), crypto_pwhash_argon2id_OPSLIMIT_INTERACTIVE,
                                       crypto_pwhash_argon2id_MEMLIMIT_INTERACTIVE) != 0) return 1;
        if (crypto_pwhash_argon2id_str_verify(h, pw, strlen(pw)) == 0 && crypto_pwhash_argon2id_str_verify(h, bad, strlen(bad)) != 0)
            good++;
    }
    printf("%d\n", good);
    return 0;
}
