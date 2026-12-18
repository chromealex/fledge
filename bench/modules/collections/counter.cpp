#include <algorithm>
#include <cstdio>
#include <functional>
#include <unordered_map>
#include <vector>

int main() {
    std::unordered_map<int, int> c;
    long long x = 1;
    for (int i = 0; i < 5000000; i++) {
        x = x * 48271 % 2147483647;
        c[(int)(x % 100000)]++;
    }
    std::vector<int> counts;
    for (auto &kv : c) counts.push_back(kv.second);
    std::partial_sort(counts.begin(), counts.begin() + 5, counts.end(), std::greater<int>());
    printf("%zu", c.size());
    for (int i = 0; i < 5; i++) printf(" %d", counts[i]);
    printf("\n");
}
