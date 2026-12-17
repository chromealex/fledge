// Powers, logarithms and rounding over 5 million points.
#include <math.h>
#include <stdio.h>

int main(void) {
    double s = 0.0;
    for (int i = 0; i < 5000000; i++) {
        double x = i * 0.000002;
        s += pow(x, 1.5) + exp(-x) + log(x + 1.0) + log2(x + 1.0) + log10(x + 1.0) + round(x * 3.7) + ceil(x) + trunc(-x);
    }
    printf("%lld\n", (long long)s);
    return 0;
}
