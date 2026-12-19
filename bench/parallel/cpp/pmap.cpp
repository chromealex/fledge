// pmap: fill out[i] = floor(sqrt(i)) with tbb::parallel_for, then sum it with tbb::parallel_reduce.
#include <tbb/tbb.h>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <memory>

int main(int argc, char **argv) {
    int64_t n = argc > 1 ? atoll(argv[1]) : 100000000;
    const char *t = getenv("THREADS");
    tbb::global_control limit(tbb::global_control::max_allowed_parallelism, t ? atoi(t) : 28);
    std::unique_ptr<uint32_t[]> out(new uint32_t[n]);
    tbb::parallel_for(tbb::blocked_range<int64_t>(0, n), [&](const tbb::blocked_range<int64_t> &r) {
        for (int64_t i = r.begin(); i != r.end(); i++)
            out[i] = (uint32_t)std::sqrt((double)i);
    });
    int64_t total = tbb::parallel_reduce(
        tbb::blocked_range<int64_t>(0, n), int64_t(0),
        [&](const tbb::blocked_range<int64_t> &r, int64_t acc) {
            for (int64_t i = r.begin(); i != r.end(); i++)
                acc += out[i];
            return acc;
        },
        std::plus<int64_t>());
    printf("%lld\n", (long long)total);
}
