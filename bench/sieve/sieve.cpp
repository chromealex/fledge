#include <cstdint>
#include <iostream>
#include <vector>
int main() {
    volatile int32_t vn = 50000000; int32_t n = vn;
    std::vector<uint8_t> composite(n + 1, 0);
    int32_t count = 0;
    for (int32_t i = 2; i <= n; i++)
        if (!composite[i]) {
            count++;
            for (int64_t j = (int64_t)i * i; j <= n; j += i) composite[j] = 1;
        }
    std::cout << count << "\n";
}
