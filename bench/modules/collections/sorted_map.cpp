#include <cstdio>
#include <iterator>
#include <map>

int main() {
    std::map<int, int> m;
    long long x = 1;
    for (int i = 0; i < 500000; i++) {
        x = x * 48271 % 2147483647;
        m[(int)(x % 2000000)] = i;
    }
    long long found = 0, sum = 0;
    for (int i = 0; i < 500000; i++) {
        x = x * 48271 % 2147483647;
        auto it = m.find((int)(x % 2000000));
        if (it != m.end()) { found++; sum += it->second; }
    }
    for (int i = 0; i < 100000; i++) {
        x = x * 48271 % 2147483647;
        m.erase((int)(x % 2000000));
    }
    long long inside = 0;
    for (int i = 0; i < 10000; i++) {
        x = x * 48271 % 2147483647;
        int lo = (int)(x % 2000000);
        inside += std::distance(m.lower_bound(lo), m.lower_bound(lo + 1000));
    }
    long long check = 0, n = 0;
    for (auto &kv : m) { n++; check += kv.first * (n % 7); }
    printf("%zu %lld %lld %lld %lld\n", m.size(), found, sum, inside, check);
}
