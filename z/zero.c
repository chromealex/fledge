#include <stdio.h>
#include <stdlib.h>
__attribute__((noinline)) static double a(int n) { return 0.0 - (double)n; }
__attribute__((noinline)) static double b(int n) { double x = (double)n; return 0.0 - x; }
__attribute__((noinline)) static double c(double x) { return 0.0 - x; }
__attribute__((noinline)) static float d(int n) { return 0.0f - (float)n; }
__attribute__((noinline)) static double e(int n) { return 0.0 - (double)n * 2.0; }
__attribute__((noinline)) static double f(int n) { return 0.0 - (double)(n < 0 ? -n : n); }
__attribute__((noinline)) static double g(int n) { double z = 0.0; for (int i = 0; i < 3; i++) z = 0.0 - (double)(n * i); return z; }
int main(int k, char **v) { int n = k > 5 ? atoi(v[1]) : 0; printf("%.1f %.1f %.1f %.1f %.1f %.1f %.1f\n", a(n), b(n), c((double)n), d(n), e(n), f(n), g(n)); }
