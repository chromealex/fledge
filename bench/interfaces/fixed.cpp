// Fixed point with operators (AIVERSE Fixed: Q47.16 in int64, rounded 128-bit multiply): 1e8 steps of x = x * a + b.
#include <cstdint>
#include <cstdio>

struct Fixed {
    int64_t raw = 0;
    static constexpr Fixed fromRaw(int64_t r) { Fixed f; f.raw = r; return f; }
    constexpr Fixed operator+(Fixed o) const { return fromRaw(raw + o.raw); }
    Fixed operator*(Fixed o) const {
        __int128 p = (__int128)raw * o.raw + 32768;
        return fromRaw((int64_t)(p >> 16));
    }
    constexpr bool operator<(Fixed o) const { return raw < o.raw; }
};

int main() {
    Fixed a = Fixed::fromRaw(65530), b = Fixed::fromRaw(66), lim = Fixed::fromRaw(65536LL * 1000);
    Fixed x = Fixed::fromRaw(65536);
    int n = 0;
    for (int i = 0; i < 100000000; i++) {
        x = x * a + b;
        if (lim < x) n++;
    }
    printf("%lld\n%d\n", (long long)x.raw, n);
}
