// Random chunked bodies, good and broken ones, looked at whole and in random parts: h_chunks of std/http.c must
// decide the same. The script includes h_token, h_field_value and h_chunks as they stand there.
#include <ctype.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "http_part.c"

static uint64_t seed = 88172645463325252ull;
static unsigned rnd(unsigned n) {
    seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
    return (unsigned)(seed >> 13) % n;
}
static char b[1 << 19], moved[1 << 19];
static size_t k;
static void fill(const char *of, size_t n) {
    size_t l = strlen(of);
    while (n--) b[k++] = of[rnd((unsigned)l)];
}

int main(void) {
    long good = 0, refused = 0, bad = 0, at_limit = 0;
    for (int round = 0; round < 60000; round++) {
        size_t sum = 0;
        k = 0;
        for (unsigned c = rnd(6); c; c--) {
            size_t z = 1 + rnd(rnd(5) ? 30 : 3000), s = k;
            k += (size_t)sprintf(b + k, rnd(2) ? "%zx" : "%zX", z);
            if (rnd(6) == 0) fill(" \t", rnd(8) ? rnd(5) : 4080 + rnd(30));
            if (rnd(5) == 0) { b[k++] = ';'; fill("ab=\" ", rnd(20) ? rnd(9) : 4080 + rnd(30)); }
            if (k - s == 4096 || k - s == 4097) at_limit++;
            b[k++] = '\r'; b[k++] = '\n';
            fill("ab\r\n0", z);
            sum += z;
            b[k++] = '\r'; b[k++] = '\n';
        }
        k += (size_t)sprintf(b + k, "0\r\n");
        if (rnd(3) == 0) k += (size_t)sprintf(b + k, "a: b\r\n");
        if (rnd(500) == 0) { // trailers about as long as their limit
            k += (size_t)sprintf(b + k, "long: ");
            fill("xy", H_MAX_HEAD - 20 + rnd(30));
            k += (size_t)sprintf(b + k, "\r\n");
        }
        k += (size_t)sprintf(b + k, "\r\n");
        if (rnd(2)) b[rnd((unsigned)k)] = rnd(2) ? "\r\n;0 f:"[rnd(7)] : (char)rnd(256);
        size_t max = rnd(3) ? 1 << 20 : rnd(3) ? sum + rnd(3) - 1 : rnd(3000);
        if (max > 1 << 20) max = 0;
        size_t r = 0, w = 0;
        long whole = h_chunks(b, k, &r, &w, max, 0), part;
        size_t whole_r = r, at = 0;
        r = w = 0;
        do {
            at += 1 + rnd(rnd(2) ? 5 : 2000);
            if (at > k) at = k;
            part = h_chunks(b, at, &r, &w, max, 0);
        } while (part == -1 && at < k);
        whole >= 0 ? good++ : refused++;
        if (part != whole || (whole >= 0 && r != whole_r)) {
            if (bad++ < 5) printf("FAIL whole %ld, in parts %ld at %zu of %zu bytes\n", whole, part, at, k);
        }
        if (whole >= 0) { // decoding gives as many bytes as checking said
            memcpy(moved, b, k);
            r = w = 0;
            if (h_chunks(moved, k, &r, &w, max, 1) != whole) { bad++; printf("FAIL decoded another length than %ld\n", whole); }
        }
    }
    if (good < 10000 || refused < 10000 || at_limit < 20) { printf("FAIL the bodies test too little: %ld good, %ld refused, %ld at the limit\n", good, refused, at_limit); bad++; }
    return bad != 0;
}
