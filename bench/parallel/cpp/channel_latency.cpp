// Use the same oneTBB queues and stop sentinel as pipe.cpp.
#include <tbb/concurrent_queue.h>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <iostream>
#include <thread>
#include <vector>

static void probe(int capacity, int size, int gap, int n) {
    using namespace std::chrono;
    tbb::concurrent_bounded_queue<int32_t> input, reply;
    input.set_capacity(capacity);
    reply.set_capacity(capacity);
    std::thread worker([&] {
        int32_t i = 0;
        for (;;) {
            int32_t x;
            input.pop(x);
            if (x == -1) return;
            if (x != i) std::abort();
            i++;
            if (i % size == 0) reply.push(i);
        }
    });
    std::vector<int64_t> samples;
    for (int i = 0; i <= n; i++) {
        if (gap > 0) std::this_thread::sleep_for(milliseconds(gap));
        auto start = steady_clock::now();
        for (int j = 0; j < size; j++) input.push(i * size + j);
        int32_t got;
        reply.pop(got);
        auto elapsed = duration_cast<nanoseconds>(steady_clock::now() - start);
        if (got != (i + 1) * size) std::abort();
        if (i > 0) samples.push_back(elapsed.count());
    }
    input.push(-1);
    worker.join();
    if (samples.size() != static_cast<size_t>(n)) std::abort();
    std::sort(samples.begin(), samples.end());
    std::cout << capacity << ' ' << size << ' ' << gap << ' ' << n << ' '
              << samples[(50*n-1)/100] << ' ' << samples[(95*n-1)/100] << ' '
              << samples[(99*n-1)/100] << '\n';
}

int main() {
    std::cout << "capacity messages gap_ms samples p50_ns p95_ns p99_ns\n";
    probe(1, 1, 0, 5000);
    probe(64, 1, 0, 5000);
    probe(1024, 1, 0, 5000);
    probe(1024, 1, 2, 100);
    probe(64, 32, 0, 500);
    probe(64, 128, 0, 500);
    probe(1024, 32, 0, 500);
    probe(1024, 128, 0, 500);
}
