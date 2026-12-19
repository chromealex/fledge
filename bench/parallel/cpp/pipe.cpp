// pipe: producer -> tbb::concurrent_bounded_queue -> THREADS worker threads (mix) -> queue -> collector (main).
#include <tbb/concurrent_queue.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <thread>
#include <vector>

static uint32_t mix(uint32_t h) {
    for (int i = 0; i < 100; i++)
        h = h * 1664525u + 1013904223u;
    return h;
}

int main(int argc, char **argv) {
    int64_t n = argc > 1 ? atoll(argv[1]) : 2000000;
    const char *t = getenv("THREADS");
    int threads = t ? atoi(t) : 28;
    tbb::concurrent_bounded_queue<int64_t> in, out; // -1 in `in` tells a worker to stop
    in.set_capacity(1024);
    out.set_capacity(1024);
    std::thread producer([&] {
        for (int64_t i = 0; i < n; i++)
            in.push(i);
        for (int k = 0; k < threads; k++)
            in.push(-1);
    });
    std::vector<std::thread> workers;
    for (int k = 0; k < threads; k++)
        workers.emplace_back([&] {
            for (int64_t v; in.pop(v), v >= 0;)
                out.push(mix((uint32_t)v));
        });
    int64_t total = 0;
    for (int64_t i = 0, v; i < n; i++) {
        out.pop(v);
        total += v;
    }
    producer.join();
    for (auto &w : workers)
        w.join();
    printf("%lld\n", (long long)total);
}
