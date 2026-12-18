// Ed25519: 20,000 messages signed and verified, and each checked against a changed message.
// pkg: libsodium
#include <sodium.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    if (sodium_init() < 0) return 1;
    unsigned char pk[32], sk[64], sig[64];
    crypto_sign_ed25519_keypair(pk, sk);
    int good = 0;
    for (int i = 0; i < 20000; i++) {
        char m[64], bad[64];
        snprintf(m, sizeof m, "message %d", i);
        snprintf(bad, sizeof bad, "%s.", m);
        crypto_sign_ed25519_detached(sig, NULL, (unsigned char *)m, strlen(m), sk);
        if (crypto_sign_ed25519_verify_detached(sig, (unsigned char *)m, strlen(m), pk) == 0 &&
            crypto_sign_ed25519_verify_detached(sig, (unsigned char *)bad, strlen(bad), pk) != 0)
            good++;
    }
    printf("%d\n", good);
    return 0;
}
