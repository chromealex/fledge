// C that calls functions of a Fledge program, given by name for `fn(...)` parameters of `extern fn`.
#include <stdint.h>
#include <stddef.h>
int64_t apply_twice(int64_t (*f)(int64_t), int64_t x) { return f(f(x)); }
void each(void (*f)(int32_t), int32_t n) { for (int32_t i = 0; i < n; i++) f(i); }
double fold(double (*f)(double, double), const double *xs, int64_t n) {
    double acc = 0;
    for (int64_t i = 0; i < n; i++) acc = f(acc, xs[i]);
    return acc;
}
