#include "lib.h"
#include <stdio.h>
#include <string.h>

static int errors;
static void count(void *ctx, const char *json) { (void)ctx; (void)json; errors++; }

int main(void) {
    int64_t sum = 0;
    int bad = 0;
    lib_on_error(count, NULL);
    for (int r = 0; r < 3000; r++) {
        const int n = r % 3 == 0 ? 100000 : r % 3 == 1 ? 10 : 5000, wrong = r % 5 == 0;
        int32_t c[2] = { 5, 6 };
        const fl_str t = numbers_text(r % 10);
        sum += numbers_total(n, wrong ? n : 0);
        if (wrong != (lib_error() != NULL)) bad++;
        if (t.len != 8 || memcmp(t.ptr, "number ", 7) || t.ptr[7] != '0' + r % 10) bad++;
        if (!numbers_changed((fl_arr_int){ c, 2 }, n) || c[0] != 5) bad++;
    }
    Span s = { 10, 20, 8.0 };
    for (int r = 0; r < 1000; r++) {
        const fl_str t = numbers_text(r % 10);
        const Span g = numbers_grown(s, 2, r % 50 ? 10 : 60000);
        if (t.len != 8 || memcmp(t.ptr, "number ", 7) || t.ptr[7] != '0' + r % 10) bad++;
        const Span m = numbers_moved(s, 5);
        if (g.from != 8 || g.to != 22 || g.weight != 4.0 || m.from != 15 || m.to != 25 || m.weight != 4.0) bad++;
        if (numbers_least(2.0, 1.0, false) != 1.0 || numbers_least(2.0, 1.0, true) != 2.0 || numbers_part(7, 2) != 3 || numbers_deep(20) != 20 || numbers_set() != 3) bad++;
        // an error of the call before is gone after a call that goes straight in
        if (numbers_part(1, 0) != 0 || !lib_error()) bad++;
        numbers_least(1.0, 2.0, false);
        if (lib_error()) bad++;
        const Span none = numbers_grown(s, 1, 0);
        if (none.from || none.to || none.weight != 0.0 || !lib_error()) bad++;
    }
    printf("sum %lld, errors %d, bad %d\n", (long long)sum, errors, bad);
    return 0;
}
