#include <cstdint>
#include <iostream>
#include <vector>

int main() {
    volatile int64_t vn = 5000000;
    std::vector<int32_t> xs(vn);
    for (size_t i = 0; i < xs.size(); i++) xs[i] = int32_t(int64_t(i) * 7919 % 1000003);
    int64_t total = 0;
    for (int32_t r = 1; r < 21; r++) {
        int32_t low = r * 40000;
        for (int32_t x : xs)
            if (x > low) total += x * r % 1000;
    }
    std::cout << total << "\n";
}
