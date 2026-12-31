#include <stdio.h>
#include <string.h>
#include <stdint.h>
typedef float f4 __attribute__((vector_size(16)));
typedef double d2 __attribute__((vector_size(16)));
#define N __attribute__((noinline)) static
static volatile int zero; 
N double want_sub(int n) { volatile double a = 0.0, b = (double)n; return a - b; }
#define F(name, type, e) N type name(int n) { return (type)(e); }
F(p1, double, -0.0 + (double)n)              /* 0.0 */
F(p2, double, 0.0 + (double)n)               /* 0.0 */
F(p3, double, 0.0 + -(double)n)              /* 0.0 */
F(p4, double, -(double)n + 0.0)              /* 0.0 */
F(p5, double, -0.0 - (double)n)              /* -0.0 */
F(p6, double, (double)n - 0.0)               /* 0.0 */
F(p7, double, -(0.0 - (double)n))            /* -0.0 */
F(p8, double, -((double)n - 0.0))            /* -0.0 */
F(p9, double, (double)n * -1.0)              /* -0.0 */
F(p10, double, (double)n - (double)n)        /* 0.0 */
F(p11, double, (double)n + (double)n)        /* 0.0 */
F(p12, double, 0.0 - (double)(int64_t)n * 1.0) /* 0.0 */
F(p13, double, 0.0 - __builtin_fabs((double)n)) /* 0.0 */
F(p14, double, 0.0 - (double)n * (double)n)  /* 0.0 */
F(p15, double, 0.0 - __builtin_sqrt((double)n)) /* 0.0 */
F(p16, double, (double)n * 0.0)              /* 0.0 */
F(p17, float, 0.0f - (float)n)               /* 0.0 */
F(p18, double, 0.0 / ((double)n - 1.0))      /* -0.0 */
F(p19, double, -((double)n + (double)n))     /* -0.0 */
F(p20, double, -((double)n - (double)n))     /* -0.0 */
N float v1(int n) { f4 r = (f4){0, 0, 0, 0} - (f4){(float)n, (float)n, (float)n, (float)n}; return r[1]; }
N float v2(int n) { f4 r = (f4){0, 0, 0, 0} - ((float)n + (f4){0, 0, 0, 0}); return r[1]; }
N double v3(int n) { d2 r = (d2){0, 0} - (d2){(double)n, 1.0}; return r[0]; }
N double v4(int n) { d2 r = 0.0 - (d2){(double)n, 1.0}; return r[0]; }
N double t1(int n) { double t = (double)n; return 0.0 - t; }
N float t2(int n) { float t = (float)n; return 0.0f - t; }
int main(void) {
    int n = zero;
    const char *w = "+ + + + - + - - - + + + + + + + + - - - + + + + + +";
    double r[] = { p1(n), p2(n), p3(n), p4(n), p5(n), p6(n), p7(n), p8(n), p9(n), p10(n), p11(n), p12(n), p13(n), p14(n), p15(n), p16(n), p17(n), p18(n), p19(n), p20(n), v1(n), v2(n), v3(n), v4(n), t1(n), t2(n) };
    int bad = 0;
    for (int i = 0; i < 26; i++) if ((w[2 * i] == '-') != !!__builtin_signbit(r[i])) { bad = 1; printf("%s%d ", i < 20 ? "p" : i < 24 ? "v" : "t", i < 20 ? i + 1 : i < 24 ? i - 19 : i - 23); }
    puts(bad ? "wrong" : "all right");
}
