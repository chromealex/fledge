#include <cstdio>
#include <functional>
#include <queue>
#include <vector>

int main() {
    std::priority_queue<int, std::vector<int>, std::greater<int>> h;
    long long x = 1, sum = 0;
    for (int i = 0; i < 2000000; i++) {
        x = x * 48271 % 2147483647;
        h.push((int)(x % 1000000000));
        if (i % 2 == 1) { sum += h.top(); h.pop(); }
    }
    int prev = -1;
    bool sorted = true;
    while (!h.empty()) {
        int v = h.top();
        h.pop();
        if (v < prev) sorted = false;
        prev = v;
        sum += v;
    }
    printf("%lld %s\n", sum, sorted ? "true" : "false");
}
