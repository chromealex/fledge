#include <cstdint>
#include <iostream>
#include <vector>

int main() {
    volatile int64_t vn = 5000000;
    std::vector<int64_t> xs(vn);
    for (size_t i = 0; i < xs.size(); i++) xs[i] = int64_t(i) * 7919 % 1000003;
    int64_t total = 0;
    for (int64_t r = 1; r < 21; r++) {
        int64_t low = r * 40000;
        for (int64_t x : xs)
            if (x > low) total += x * r % 1000;
    }
    std::cout << total << "\n";
}
