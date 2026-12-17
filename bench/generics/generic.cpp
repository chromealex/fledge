// generic.fdg in C++, with templates
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <optional>
#include <vector>

template <typename T> struct Stack {
    std::vector<T> items;
};

template <typename T> int32_t search(const std::vector<T> &a, T x) {
    size_t lo = 0, hi = a.size();
    while (lo < hi) {
        size_t mid = (lo + hi) / 2;
        if (a[mid] < x) lo = mid + 1;
        else hi = mid;
    }
    return (int32_t)lo;
}

template <typename T> T dot(const std::vector<T> &a, const std::vector<T> &b, T zero) {
    T s = zero;
    for (size_t i = 0; i < a.size(); i++) s = s + a[i] * b[i];
    return s;
}

template <typename T> void put(Stack<T> &s, T x) { s.items.push_back(x); }

template <typename T> std::optional<T> take(Stack<T> &s) {
    if (s.items.empty()) return std::nullopt;
    T x = s.items.back();
    s.items.pop_back();
    return x;
}

int main(int argc, char **argv) {
    const int n = 1000000;
    if (!strcmp(argv[1], "search")) {
        std::vector<int64_t> ints(n);
        std::vector<double> floats(n);
        for (int i = 0; i < n; i++) ints[i] = (int64_t)i * 3, floats[i] = i * 0.5;
        uint64_t r = 12345;
        int64_t found = 0;
        for (int k = 0; k < 1000000; k++) {
            r = r * 6364136223846793005ULL + 1442695040888963407ULL;
            int64_t x = (int64_t)(r >> 33) % ((int64_t)n * 3);
            found += search(ints, x);
            found += search(floats, (double)x * 0.25);
        }
        printf("%lld\n", (long long)found);
    } else if (!strcmp(argv[1], "dot")) {
        std::vector<double> fs(n);
        std::vector<int64_t> ls(n);
        for (int i = 0; i < n; i++) fs[i] = (i % 1000) * 0.5, ls[i] = i % 1000;
        double d = 0;
        int64_t e = 0;
        for (int k = 0; k < 400; k++) d += dot(fs, fs, 0.0), e += dot(ls, ls, (int64_t)0);
        printf("%lld\n%lld\n", (long long)d, (long long)e);
    } else {
        Stack<int64_t> s;
        Stack<double> t;
        int64_t total = 0;
        double ftotal = 0;
        for (int64_t i = 0; i < 40000000; i++) {
            put(s, i);
            put(t, (double)(i % 100));
            if (i % 3 == 0) total += take(s).value_or(0), ftotal += take(t).value_or(0.0);
        }
        while (!s.items.empty()) total += take(s).value_or(0), ftotal += take(t).value_or(0.0);
        printf("%lld\n%lld\n", (long long)total, (long long)ftotal);
    }
}
