#include <cstdint>
#include <iostream>
#include <memory>

struct Tree {
    std::unique_ptr<Tree> left, right;
};

static std::unique_ptr<Tree> build(int64_t depth) {
    auto t = std::make_unique<Tree>();
    if (depth > 0) {
        t->left = build(depth - 1);
        t->right = build(depth - 1);
    }
    return t;
}
static int64_t size(const Tree &t) {
    return t.left ? 1 + size(*t.left) + size(*t.right) : 1;
}

int main() {
    volatile int64_t vtop = 16;
    int64_t top = vtop;
    auto longest = build(top);
    for (int64_t depth = 4; depth <= top; depth += 4) {
        int64_t rounds = int64_t(1) << (top - depth + 4), total = 0;
        for (int64_t i = 0; i < rounds; i++) total += size(*build(depth));
        std::cout << rounds << " trees of depth " << depth << ": " << total << "\n";
    }
    std::cout << size(*longest) << "\n";
}
