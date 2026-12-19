// psum: sum of the Collatz steps of 1..n with tbb::parallel_reduce.
#include <tbb/tbb.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

static int64_t steps(int64_t x) {
    int64_t s = 0;
    while (x != 1) {
        x = x % 2 == 0 ? x / 2 : 3 * x + 1;
        s++;
    }
    return s;
}

int main(int argc, char **argv) {
    int64_t n = argc > 1 ? atoll(argv[1]) : 20000000;
    const char *t = getenv("THREADS");
    tbb::global_control limit(tbb::global_control::max_allowed_parallelism, t ? atoi(t) : 28);
    int64_t total = tbb::parallel_reduce(
        tbb::blocked_range<int64_t>(1, n + 1), int64_t(0),
        [](const tbb::blocked_range<int64_t> &r, int64_t acc) {
            for (int64_t i = r.begin(); i != r.end(); i++)
                acc += steps(i);
            return acc;
        },
        std::plus<int64_t>());
    printf("%lld\n", (long long)total);
}
