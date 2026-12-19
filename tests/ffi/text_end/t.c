// C functions that are named like those of the standard modules (see src/check.rs, `sized`)
#include <stdint.h>
#include <string.h>
// reads up to the zero byte
int64_t fdg_test_zero(const char *s, int64_t flag) { return (int64_t)strlen(s) + flag; }
// gets the length
int64_t fdg_test_length(const char *s, int64_t n) {
    int64_t sum = 0;
    for (int64_t i = 0; i < n; i++) sum += s[i] == 'x';
    return sum;
}
