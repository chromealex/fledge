#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static int fib(int n) {
    return n < 2 ? n : fib(n-1) + fib(n-2);
}

static void quick(double *a, int lo, int hi) {
    int i = lo, j = hi;
    double pivot = a[(lo+hi)/2];
    while (i <= j) {
        while (a[i] < pivot) i++;
        while (a[j] > pivot) j--;
        if (i <= j) {
            double tmp = a[i];
            a[i++] = a[j];
            a[j--] = tmp;
        }
    }
    if (lo < j) quick(a, lo, j);
    if (i < hi) quick(a, i, hi);
}

int main(int argc, char **argv) {
    if (argc != 4) return 1;
    int n = atoi(argv[2]), rounds = atoi(argv[3]);
    if (strcmp(argv[1], "iteration_pi_sum") == 0) {
        double last = 1, total = 0;
        for (int r = 0; r < rounds; r++) {
            int stop = n + (int)last;
            last = 0;
            for (int i = 1; i < stop; i++) {
                double k = i;
                last += 1 / (k*k);
            }
            total += last;
        }
        printf("%.17g\n", total);
    } else if (strcmp(argv[1], "recursion_fibonacci") == 0) {
        int last = 0, total = 0;
        for (int r = 0; r < rounds; r++) {
            last = fib(n + last%5);
            total += last;
        }
        printf("%d\n", total);
    } else {
        double *a = malloc(n * sizeof(*a));
        if (!a) return 2;
        long long seed = 17, digest = 0;
        for (int r = 0; r < rounds; r++) {
            for (int i = 0; i < n; i++) {
                seed = seed * 48271 % 2147483647;
                a[i] = seed / 2147483648.0;
            }
            quick(a, 0, n-1);
            for (int i = 0; i < n; i++)
                digest += (long long)(a[i]*2147483648.0) * (i+1);
            digest %= 2147483647;
        }
        printf("%lld\n", digest);
        free(a);
    }
}
