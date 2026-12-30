#include <stdio.h>
#include <stdlib.h>
__attribute__((noinline)) static long long *mk(long long n) {
    long long *a = malloc(16);
    a[0] = n; a[1] = n * 12;
    return a;
}
__attribute__((noinline)) static long long *f(int v) { return mk(v > 0 ? v : 0); }
int main(void) {
    long long *a = f(4097), *b = f(0);
    printf("%lld %lld\n", a[0], b[0]);
    return 0;
}
