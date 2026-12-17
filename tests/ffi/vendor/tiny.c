// A small C file of a program, named by `link "vendor/tiny.c"` in tests/ffi/main.fdg.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int64_t total; int32_t count; } counter;

counter *counter_new(void) { return calloc(1, sizeof(counter)); }
void counter_add(counter *c, int64_t x) { c->total += x; c->count++; }
int64_t counter_total(const counter *c) { return c->total; }
int32_t counter_count(const counter *c) { return c->count; }
void counter_free(counter *c) { free(c); }

double mean(const double *xs, int64_t n) {
    double s = 0;
    for (int64_t i = 0; i < n; i++) s += xs[i];
    return n ? s / (double)n : 0;
}
void scale_f32(float *xs, int32_t n, float k) { for (int32_t i = 0; i < n; i++) xs[i] *= k; }
int16_t neg16(int16_t x) { return (int16_t)-x; }
uint32_t big32(void) { return 4000000000u; }
int8_t minus_one(void) { return -1; }
_Bool is_even(int64_t x) { return x % 2 == 0; }
// a static buffer: the text is copied into a Fledge str right after the call
const char *greet(const char *name) {
    static char b[64];
    strcpy(b, "hi ");
    strncat(b, name, 50);
    return b;
}
const char *nothing(void) { return NULL; }
int64_t add(int64_t a, int64_t b) { return a + b; }
