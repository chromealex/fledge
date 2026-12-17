// C that calls Fledge function values given for `fn(...)` parameters of `extern fn`. A function value is the
// address of a closure whose first word is the code; the code takes the closure, then the arguments.
#include <stdint.h>
#include <stddef.h>
#define CODE(f, type) ((type) * (void **)(f))
int64_t apply_twice(void *f, int64_t x) {
    int64_t (*g)(void *, int64_t) = CODE(f, int64_t (*)(void *, int64_t));
    return g(f, g(f, x));
}
void each(void *f, int32_t n) {
    for (int32_t i = 0; i < n; i++) CODE(f, void (*)(void *, int32_t))(f, i);
}
double fold(void *f, const double *xs, int64_t n) {
    double acc = 0;
    for (int64_t i = 0; i < n; i++) acc = CODE(f, double (*)(void *, double, double))(f, acc, xs[i]);
    return acc;
}
