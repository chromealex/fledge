#include <cstdint>
#include <iostream>
#include <vector>
int main() {
    volatile int64_t vn = 50000000; int64_t n = vn;
    std::vector<uint8_t> composite(n + 1, 0);
    int64_t count = 0;
    for (int64_t i = 2; i <= n; i++)
        if (!composite[i]) {
            count++;
            for (int64_t j = i * i; j <= n; j += i) composite[j] = 1;
        }
    std::cout << count << "\n";
}
