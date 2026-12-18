#include <cstdio>
#include <deque>

int main() {
    std::deque<int> d;
    long long sum = 0;
    for (int i = 0; i < 10000000; i++) {
        d.push_back(i);
        if (i % 3 == 0) d.push_front(i);
        if (i % 2 == 0 && !d.empty()) { sum += d.front(); d.pop_front(); }
        if (i % 5 == 0 && !d.empty()) { sum += d.back(); d.pop_back(); }
    }
    printf("%zu %lld\n", d.size(), sum);
}
