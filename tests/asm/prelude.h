// What the "simd" block of src/runtime.c needs when tests compile it on its own (tests/asm.sh, tests/regex_engine.sh):
// sed -n '/---- simd begin/,/---- simd end/p' src/runtime.c, compiled after this file.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE // memmem
#endif
#if defined(__APPLE__) && !defined(_DARWIN_C_SOURCE)
#define _DARWIN_C_SOURCE
#endif
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define TN static __attribute__((unused))
#define TN_VAR static
#define TN_INIT(...) = __VA_ARGS__
#ifdef _WIN32
static void *tn_memmem(const void *h, size_t hn, const void *n, size_t nn) {
    const char *a = h, *end = a + hn, *b = n;
    if (!nn) return (void *)a;
    while ((size_t)(end - a) >= nn) {
        a = memchr(a, b[0], (size_t)(end - a) - nn + 1);
        if (!a) return 0;
        if (memcmp(a, b, nn) == 0) return (void *)a;
        a++;
    }
    return 0;
}
#define memmem tn_memmem
#endif
