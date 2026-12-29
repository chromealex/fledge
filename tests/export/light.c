/* The short calls of functions that only compute (light.fdg) give what the full ones gave. */
#include "light.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef NDEBUG
#error the test needs assert
#endif

static int handled;
static void on_error(void *ctx, const char *json) { (void)ctx; handled++; assert(strstr(json, "FDG1")); }
static int32_t nested(void *ctx, int32_t x) {
    int32_t a[2] = { 5, 6 };
    (void)ctx;
    assert(light_at((fl_arr_int){ a, 2 }, 9) == 0); /* an error inside of a call of Fledge ends only the inner one */
    return light_at((fl_arr_int){ a, 2 }, 1) + light_twice(x);
}

int main(void) {
    int32_t a[3] = { 1, 2, 3 };
    fl_arr_int all = { a, 3 }, none = { 0, 0 };
    /* the first call of the thread is one of them */
    assert(light_twice(21) == 42);
    assert(light_error() == NULL);
    Spot p = light_moved((Spot){ 1, 2 }, 0.5f);
    assert(p.x == 1.5f && p.y == 1.5f);
    assert(light_total(all) == 6 && light_total(none) == 0);
    light_doubled(all);
    assert(a[0] == 2 && a[2] == 6);
    light_on_error(on_error, NULL);
    for (int round = 0; round < 3; round++) {
        assert(light_at(all, 1) == 4 && light_error() == NULL);
        assert(light_at(all, 3) == 0 && strstr(light_error(), "FDG1001") && light_error_code() == -1);
        assert(light_twice(1) == 2 && light_error() == NULL);
        assert(light_part(7, 0) == 0 && strstr(light_error(), "FDG1002"));
        assert(light_part(7, 2) == 3 && light_error() == NULL);
    }
    assert(handled == 6);
    /* an array that is not there: the full call reports it */
    assert(light_total((fl_arr_int){ a, -1 }) == 0 && light_error() != NULL);
    /* texts: short ones, with and without a length, empty ones, and long ones */
    char *text = malloc(1000);
    assert(text);
    memset(text, ' ', 999);
    text[999] = 0;
    assert(light_spaces(fl_cstr("a b c")) == 2 && light_error() == NULL);
    assert(light_spaces((fl_str){ "a b c", 2 }) == 1);
    assert(light_spaces((fl_str){ NULL, 0 }) == 0);
    for (int n = 240; n < 260; n++) assert(light_spaces((fl_str){ text, n }) == n);
    assert(light_spaces(fl_cstr(text)) == 999);
    assert(light_vowel('u') && !light_vowel('x'));
    free(text);
    /* what an earlier full call gave stays */
    fl_arr_int kept = light_same(all);
    for (int i = 0; i < 100; i++) assert(light_total(kept) == 12);
    assert(kept.len == 3 && kept.ptr[1] == 4);
    assert(light_sum_to(1000) == 500500);
    handled = 0;
    fl_fn_int__int f = { nested, NULL };
    assert(light_asked(f, 10) == 27 && handled == 1 && light_error() == NULL);
    assert(light_longer(all) == 4 && a[0] == 2);
    light_thread_end();
    assert(light_twice(2) == 4 && light_at(all, 0) == 2 && light_at(all, 5) == 0);
    puts("light: ok");
    return 0;
}
