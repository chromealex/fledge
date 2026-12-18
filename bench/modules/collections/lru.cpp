// The usual C++ LRU: a std::list in use order and an unordered_map to its nodes
#include <cstdio>
#include <list>
#include <unordered_map>
#include <utility>

int main() {
    const size_t cap = 50000;
    std::list<std::pair<int, int>> order;
    std::unordered_map<int, std::list<std::pair<int, int>>::iterator> idx;
    long long x = 1;
    int hits = 0;
    for (int i = 0; i < 3000000; i++) {
        x = x * 48271 % 2147483647;
        int k = (int)(x % 100000);
        auto it = idx.find(k);
        if (it != idx.end()) {
            order.splice(order.begin(), order, it->second);
            hits++;
            continue;
        }
        if (idx.size() >= cap) {
            idx.erase(order.back().first);
            order.pop_back();
        }
        order.emplace_front(k, i);
        idx[k] = order.begin();
    }
    printf("%zu %d\n", idx.size(), hits);
}
