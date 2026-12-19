// psort: a[i] = fmix32(i) >> 1, sorted with tbb::parallel_sort.
#include <tbb/tbb.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <vector>

static uint32_t fmix32(uint32_t x) {
    x ^= x >> 16;
    x *= 0x85EBCA6Bu;
    x ^= x >> 13;
    x *= 0xC2B2AE35u;
    x ^= x >> 16;
    return x;
}

int main(int argc, char **argv) {
    int64_t n = argc > 1 ? atoll(argv[1]) : 50000000;
    const char *t = getenv("THREADS");
    tbb::global_control limit(tbb::global_control::max_allowed_parallelism, t ? atoi(t) : 28);
    std::vector<uint32_t> a(n);
    tbb::parallel_for(tbb::blocked_range<int64_t>(0, n), [&](const tbb::blocked_range<int64_t> &r) {
        for (int64_t i = r.begin(); i != r.end(); i++)
            a[i] = fmix32((uint32_t)i) >> 1;
    });
    tbb::parallel_sort(a.begin(), a.end());
    int64_t sum = tbb::parallel_reduce(
        tbb::blocked_range<int64_t>(0, n), int64_t(0),
        [&](const tbb::blocked_range<int64_t> &r, int64_t acc) {
            for (int64_t i = r.begin(); i != r.end(); i++)
                acc += a[i];
            return acc;
        },
        std::plus<int64_t>());
    printf("%lld %u %u %u %u %u\n", (long long)sum, a[0], a[n / 4], a[n / 2], a[3 * n / 4], a[n - 1]);
}
