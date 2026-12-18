// utree: an irregular tree walked with a tbb::task_group per node while depth < n - 8, plain recursion below.
#include <tbb/tbb.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

constexpr int W = 100;
static int depth_max;

struct Result {
    int64_t nodes = 0;
    uint64_t sum = 0;
};

static uint32_t fmix32(uint32_t x) {
    x ^= x >> 16;
    x *= 0x85EBCA6Bu;
    x ^= x >> 13;
    x *= 0xC2B2AE35u;
    x ^= x >> 16;
    return x;
}

static Result walk(uint32_t id, int k) {
    uint32_t h = fmix32(id), w = h;
    for (uint32_t r = 0; r < W; r++)
        w = fmix32(w + r);
    Result res{1, w};
    if (k < depth_max) {
        int kids = h % 5;
        Result sub[4];
        if (k < depth_max - 8) {
            tbb::task_group g;
            for (int c = 0; c < kids; c++)
                g.run([&, c] { sub[c] = walk(h + c + 1, k + 1); });
            g.wait();
        } else
            for (int c = 0; c < kids; c++)
                sub[c] = walk(h + c + 1, k + 1);
        for (int c = 0; c < kids; c++) {
            res.nodes += sub[c].nodes;
            res.sum += sub[c].sum;
        }
    }
    return res;
}

int main(int argc, char **argv) {
    depth_max = argc > 1 ? atoi(argv[1]) : 22;
    const char *t = getenv("THREADS");
    tbb::global_control limit(tbb::global_control::max_allowed_parallelism, t ? atoi(t) : 28);
    Result r = walk(1, 0);
    printf("nodes %lld sum %llu\n", (long long)r.nodes, (unsigned long long)r.sum);
}
