// utree: an irregular tree walked with OpenMP tasks, one per child while depth < n - 8, plain recursion below.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define W 100

static int depth_max;

typedef struct {
    int64_t nodes;
    uint64_t sum;
} result;

static uint32_t fmix32(uint32_t x) {
    x ^= x >> 16;
    x *= 0x85EBCA6Bu;
    x ^= x >> 13;
    x *= 0xC2B2AE35u;
    x ^= x >> 16;
    return x;
}

static result walk(uint32_t id, int k) {
    uint32_t h = fmix32(id), w = h;
    for (uint32_t r = 0; r < W; r++)
        w = fmix32(w + r);
    result res = {1, w};
    if (k < depth_max) {
        int kids = h % 5;
        result sub[4];
        for (int c = 0; c < kids; c++) {
            if (k < depth_max - 8) {
#pragma omp task shared(sub)
                sub[c] = walk(h + c + 1, k + 1);
            } else
                sub[c] = walk(h + c + 1, k + 1);
        }
#pragma omp taskwait
        for (int c = 0; c < kids; c++) {
            res.nodes += sub[c].nodes;
            res.sum += sub[c].sum;
        }
    }
    return res;
}

int main(int argc, char **argv) {
    depth_max = argc > 1 ? atoi(argv[1]) : 22;
    result r;
#pragma omp parallel
#pragma omp single
    r = walk(1, 0);
    printf("nodes %lld sum %llu\n", (long long)r.nodes, (unsigned long long)r.sum);
    return 0;
}
