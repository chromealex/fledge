// matmul of bench/matmul in float. Argument: n (default 800).
#include <cstdio>
#include <cstdlib>
#include <vector>
int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 800;
    std::vector<float> a(n * n), b(n * n), c(n * n, 0.0f);
    for (int i = 0; i < n * n; i++) { a[i] = float(i % 7); b[i] = float(i % 5); }
    for (int i = 0; i < n; i++)
        for (int k = 0; k < n; k++) {
            float x = a[i * n + k];
            for (int j = 0; j < n; j++) c[i * n + j] += x * b[k * n + j];
        }
    double sum = 0;
    for (float v : c) sum += v;
    std::printf("%lld\n", (long long)sum);
}
