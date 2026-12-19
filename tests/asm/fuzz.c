// Differential test of the vector code (src/runtime.c "simd" block: memmem, sets3; std/encoding.c): every routine against its
// plain C version on random input of every length 0..256 and some large ones, at unaligned starts, in buffers of
// exactly the size given (so that AddressSanitizer sees any read or write past the end). tests/asm.sh builds it
// with the simd block pasted in front (-include). Prints the routines tested and exits 1 on the first difference.
#include "../../std/encoding.c"

/* what std/encoding.c takes from the runtime: room for a text that its results are written into */
static char *fuzz_rooms[64];
static int fuzz_room;
char *tn_module_room(int64_t n) {
    free(fuzz_rooms[fuzz_room % 64]);
    char *p = malloc((size_t)n + 1);
    fuzz_rooms[fuzz_room++ % 64] = p;
    p[n] = 0;
    return p;
}
void tn_module_room_end(char *p, int64_t k) { p[k] = 0; }

static uint64_t rng = 0x9e3779b97f4a7c15ull;
static uint32_t rnd(void) { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; return (uint32_t)(rng >> 11); }
static int bad;
#define CHECK(c, ...) do { if (!(c)) { fprintf(stderr, "FAIL level %d: ", lvl); fprintf(stderr, __VA_ARGS__); fputc('\n', stderr); bad = 1; return; } } while (0)

/* n bytes at offset off of a fresh buffer of exactly off + n bytes, filled from an alphabet of k letters */
static uint8_t *fresh(size_t n, size_t off, uint8_t **base) {
    *base = malloc(off + n + 1);
    return *base + off;
}
static size_t len_of(int k) { return k <= 256 ? (size_t)k : k == 257 ? 4093 : k == 258 ? 65536 + 7 : 1000003; }

static void test_memmem(int lvl) {
    for (int k = 0; k <= 259; k++) {
        size_t n = len_of(k);
        for (int round = 0; round < (k < 64 ? 40 : k <= 256 ? 8 : 2); round++) {
            uint8_t *base, *h = fresh(n, rnd() % 16, &base);
            int abc = 1 + (int)(rnd() % (round % 3 == 0 ? 3 : round % 3 == 1 ? 20 : 256));
            for (size_t i = 0; i < n; i++) h[i] = (uint8_t)('a' + rnd() % (unsigned)abc);
            for (int t = 0; t < 6; t++) {
                size_t nn = 1 + rnd() % (t < 3 ? 8 : 40);
                uint8_t *nb, *nd = fresh(nn, rnd() % 16, &nb);
                if (n >= nn && t % 2) memcpy(nd, h + rnd() % (n - nn + 1), nn); // one that is there
                else for (size_t i = 0; i < nn; i++) nd[i] = (uint8_t)('a' + rnd() % (unsigned)abc);
                tn_simd_level = 0;
                const char *want = tn_memmem_fast((const char *)h, n, (const char *)nd, nn);
                tn_simd_level = lvl;
                const char *got = tn_memmem_fast((const char *)h, n, (const char *)nd, nn);
                free(nb);
                long g = got ? (long)(got - (const char *)h) : -1, w = want ? (long)(want - (const char *)h) : -1;
                if (g != w) free(base);
                CHECK(g == w, "memmem n=%zu nn=%zu: %ld, want %ld", n, nn, g, w);
            }
            free(base);
        }
    }
}

static void test_sets3(int lvl) {
    static uint8_t sets[3][256], tab[6][16];
    for (int k = 0; k <= 259; k++) {
        size_t n = len_of(k);
        for (int round = 0; round < (k <= 256 ? 10 : 2); round++) {
            // sets of 1 to 24 bytes, some over more than 8 high nibbles (then the vector tables take every byte)
            uint8_t pool[32];
            int np = 4 + (int)(rnd() % 28);
            for (int i = 0; i < np; i++) pool[i] = (uint8_t)rnd();
            memset(sets, 0, sizeof sets);
            for (int j = 0; j < 3; j++)
                for (int m = 1 + (int)(rnd() % 24); m > 0; m--) sets[j][round % 2 ? pool[rnd() % (unsigned)np] : (uint8_t)rnd()] = 1;
            tn_sets3_tables((const uint8_t (*)[256])sets, tab);
            uint8_t *base, *h = fresh(n, rnd() % 16, &base);
            for (size_t i = 0; i < n; i++) h[i] = rnd() % 4 ? pool[rnd() % (unsigned)np] : (uint8_t)rnd();
            tn_simd_level = 0;
            size_t want = tn_sets3_fast(h, n, (const uint8_t (*)[256])sets, (const uint8_t (*)[16])tab);
            tn_simd_level = lvl;
            size_t got = tn_sets3_fast(h, n, (const uint8_t (*)[256])sets, (const uint8_t (*)[16])tab);
            free(base);
            CHECK(got == want, "sets3 n=%zu: %zu, want %zu", n, got, want);
        }
    }
}

static void test_base64(int lvl) {
    for (int k = 0; k <= 259; k++) {
        size_t n = len_of(k);
        for (int round = 0; round < (k <= 256 ? 12 : 2); round++) {
            int url = round & 1;
            uint8_t *b1, *s = fresh(n, rnd() % 16, &b1);
            for (size_t i = 0; i < n; i++) s[i] = (uint8_t)rnd();
            size_t room = 4 * ((n + 2) / 3);
            uint8_t *b2, *b3, *e0 = fresh(room, 0, &b2), *e1 = fresh(room, rnd() % 16, &b3);
            tn_simd_level = 0;
            size_t m0 = en_base64(s, n, e0, url);
            tn_simd_level = lvl;
            size_t m1 = en_base64(s, n, e1, url);
            int same = m0 == m1 && !memcmp(e0, e1, m0);
            if (same) {
                // back, and back after one byte is changed (an error somewhere, or a letter of the other alphabet)
                for (int t = 0; t < 3 && same; t++) {
                    uint8_t *b4, *txt = fresh(m0, rnd() % 16, &b4);
                    memcpy(txt, e0, m0);
                    if (t && m0) txt[rnd() % m0] = (uint8_t)(t == 1 ? rnd() : "+/-_=A\n\x80"[rnd() % 8]);
                    size_t droom = 3 * (m0 / 4) + 3;
                    uint8_t *b5, *b6, *d0 = fresh(droom, 0, &b5), *d1 = fresh(droom, rnd() % 16, &b6);
                    tn_simd_level = 0;
                    int64_t r0 = en_from_base64(txt, m0, d0, url);
                    tn_simd_level = lvl;
                    int64_t r1 = en_from_base64(txt, m0, d1, url);
                    same = r0 == r1 && (r0 < 0 || !memcmp(d0, d1, (size_t)r0)) && (t || (r0 == (int64_t)n && !memcmp(d0, s, n)));
                    if (!same) fprintf(stderr, "from_base64 url=%d m=%zu t=%d: %lld, want %lld\n", url, m0, t, (long long)r1, (long long)r0);
                    free(b4); free(b5); free(b6);
                }
            }
            free(b1); free(b2); free(b3);
            CHECK(same, "base64 n=%zu url=%d", n, url);
        }
    }
}

static void test_hex(int lvl) {
    static const char dig[] = "0123456789abcdefABCDEF";
    for (int k = 0; k <= 259; k++) {
        size_t n = len_of(k);
        for (int round = 0; round < (k <= 256 ? 12 : 2); round++) {
            uint8_t *b1, *s = fresh(n, rnd() % 16, &b1);
            for (size_t i = 0; i < n; i++) s[i] = (uint8_t)rnd();
            uint8_t *b2, *b3, *e0 = fresh(2 * n, 0, &b2), *e1 = fresh(2 * n, rnd() % 16, &b3);
            tn_simd_level = 0;
            size_t m0 = en_hex(s, n, e0);
            tn_simd_level = lvl;
            size_t m1 = en_hex(s, n, e1);
            int same = m0 == m1 && !memcmp(e0, e1, m0);
            for (int t = 0; t < 4 && same; t++) {
                // digits of both cases, an odd length, a byte that is no digit
                size_t tn = m0 - (t == 2 && m0);
                uint8_t *b4, *txt = fresh(tn, rnd() % 16, &b4);
                for (size_t i = 0; i < tn; i++) txt[i] = t ? (uint8_t)dig[rnd() % 22] : e0[i];
                if (t == 3 && tn) txt[rnd() % tn] = (uint8_t)(rnd() % 3 ? rnd() : "/:@`gG\0\xff"[rnd() % 8]);
                uint8_t *b5, *b6, *d0 = fresh(tn / 2, 0, &b5), *d1 = fresh(tn / 2, rnd() % 16, &b6);
                tn_simd_level = 0;
                int64_t r0 = en_from_hex(txt, tn, d0);
                tn_simd_level = lvl;
                int64_t r1 = en_from_hex(txt, tn, d1);
                same = r0 == r1 && (r0 < 0 || !memcmp(d0, d1, (size_t)r0)) && (t || (r0 == (int64_t)n && !memcmp(d0, s, n)));
                if (!same) fprintf(stderr, "from_hex m=%zu t=%d: %lld, want %lld\n", tn, t, (long long)r1, (long long)r0);
                free(b4); free(b5); free(b6);
            }
            free(b1); free(b2); free(b3);
            CHECK(same, "hex n=%zu", n);
        }
    }
}

int main(void) {
    int top = tn_simd_init(); // honours FLEDGE_NO_ASM; 0 means there is nothing to compare
    // Rosetta runs AVX2 but its CPUID does not say so: tests/asm.sh asks for level 2 there
    if (getenv("ASM_LEVEL")) top = atoi(getenv("ASM_LEVEL"));
    printf("vector level %d (%s)\n", top,
#if defined(TN_NEON)
        "NEON"
#elif defined(TN_X86)
        top >= 2 ? "SSE2 and AVX2" : "SSE2"
#else
        "none"
#endif
    );
    for (int lvl = 1; lvl <= top; lvl++) {
        test_memmem(lvl);
        test_sets3(lvl);
        test_base64(lvl);
        test_hex(lvl);
        printf("level %d: memmem, sets3, base64, from_base64, hex, from_hex: %s\n", lvl, bad ? "DIFFER" : "same as C");
    }
    return bad;
}
