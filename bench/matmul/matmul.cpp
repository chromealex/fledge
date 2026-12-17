#include <cstdint>
#include <iostream>
#include <vector>
int main() {
    volatile int64_t vn = 800; int64_t n = vn;
    std::vector<double> a(n * n), b(n * n), c(n * n, 0.0);
    for (int64_t i = 0; i < n * n; i++) { a[i] = double(i % 7); b[i] = double(i % 5); }
    for (int64_t i = 0; i < n; i++)
        for (int64_t k = 0; k < n; k++) {
            double x = a[i * n + k];
            for (int64_t j = 0; j < n; j++) c[i * n + j] += x * b[k * n + j];
        }
    double sum = 0;
    for (double v : c) sum += v;
    std::cout << int64_t(sum) << "\n";
}
