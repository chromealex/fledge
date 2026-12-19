// psort: a[i] = fmix32(i) >> 1, sorted by a merge sort whose halves are OpenMP tasks.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CUT 8192 // ranges up to this size are sorted without new tasks

static uint32_t fmix32(uint32_t x) {
    x ^= x >> 16;
    x *= 0x85EBCA6Bu;
    x ^= x >> 13;
    x *= 0xC2B2AE35u;
    x ^= x >> 16;
    return x;
}

static void insertion(uint32_t *a, int64_t n) {
    for (int64_t i = 1; i < n; i++) {
        uint32_t v = a[i];
        int64_t j = i;
        for (; j > 0 && a[j - 1] > v; j--)
            a[j] = a[j - 1];
        a[j] = v;
    }
}

// sorts a[0..n) using tmp[0..n) as scratch
static void msort(uint32_t *a, uint32_t *tmp, int64_t n) {
    if (n <= 32) {
        insertion(a, n);
        return;
    }
    int64_t h = n / 2;
    if (n > CUT) {
#pragma omp task
        msort(a, tmp, h);
        msort(a + h, tmp + h, n - h);
#pragma omp taskwait
    } else {
        msort(a, tmp, h);
        msort(a + h, tmp + h, n - h);
    }
    int64_t i = 0, j = h, k = 0;
    while (i < h && j < n)
        tmp[k++] = a[j] < a[i] ? a[j++] : a[i++];
    while (i < h)
        tmp[k++] = a[i++];
    while (j < n)
        tmp[k++] = a[j++];
    memcpy(a, tmp, n * sizeof *a);
}

int main(int argc, char **argv) {
    int64_t n = argc > 1 ? atoll(argv[1]) : 50000000;
    uint32_t *a = malloc(n * sizeof *a), *tmp = malloc(n * sizeof *tmp);
#pragma omp parallel for schedule(static)
    for (int64_t i = 0; i < n; i++)
        a[i] = fmix32((uint32_t)i) >> 1;
#pragma omp parallel
#pragma omp single
    msort(a, tmp, n);
    int64_t sum = 0;
#pragma omp parallel for reduction(+ : sum) schedule(static)
    for (int64_t i = 0; i < n; i++)
        sum += a[i];
    printf("%lld %u %u %u %u %u\n", (long long)sum, a[0], a[n / 4], a[n / 2], a[3 * n / 4], a[n - 1]);
    free(a);
    free(tmp);
    return 0;
}
