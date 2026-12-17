// The C functions that every version calls. Compiled on its own, so no caller can inline them.
#include <stdint.h>

int64_t add(int64_t a, int64_t b) { return a + b; }

int64_t text_len(const char *s) {
    int64_t n = 0;
    while (s[n]) n++;
    return n;
}
