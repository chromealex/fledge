#include <cstdio>
#include <unordered_set>

int main() {
    std::unordered_set<int> s;
    long long x = 1;
    for (int i = 0; i < 2000000; i++) {
        x = x * 48271 % 2147483647;
        s.insert((int)(x % 1000000));
    }
    int hits = 0;
    for (int i = 0; i < 2000000; i++) {
        x = x * 48271 % 2147483647;
        hits += s.count((int)(x % 1000000));
    }
    for (int i = 0; i < 500000; i++) {
        x = x * 48271 % 2147483647;
        s.erase((int)(x % 1000000));
    }
    printf("%zu %d\n", s.size(), hits);
}
