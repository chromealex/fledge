// ptree: 10 times build a binary tree of depth n and count its nodes, both fork-join with tbb::parallel_invoke.
#include <tbb/tbb.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <memory>

constexpr int CUT = 10; // subtrees of at most this depth are handled without new tasks

struct Node {
    std::unique_ptr<Node> left, right;
};

static std::unique_ptr<Node> build(int d) {
    auto t = std::make_unique<Node>();
    if (d > CUT)
        tbb::parallel_invoke([&] { t->left = build(d - 1); }, [&] { t->right = build(d - 1); });
    else if (d > 0) {
        t->left = build(d - 1);
        t->right = build(d - 1);
    }
    return t;
}

static int64_t count(const Node *t, int d) {
    if (!t->left)
        return 1;
    int64_t l, r;
    if (d > CUT)
        tbb::parallel_invoke([&] { l = count(t->left.get(), d - 1); }, [&] { r = count(t->right.get(), d - 1); });
    else {
        l = count(t->left.get(), d - 1);
        r = count(t->right.get(), d - 1);
    }
    return 1 + l + r;
}

int main(int argc, char **argv) {
    int d = argc > 1 ? atoi(argv[1]) : 20;
    const char *t = getenv("THREADS");
    tbb::global_control limit(tbb::global_control::max_allowed_parallelism, t ? atoi(t) : 28);
    int64_t total = 0;
    for (int k = 0; k < 10; k++) {
        auto tree = build(d);
        total += count(tree.get(), d);
    }
    printf("%lld\n", (long long)total);
}
