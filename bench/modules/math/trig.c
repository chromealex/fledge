// Trigonometry over 5 million points.
#include <math.h>
#include <stdio.h>

int main(void) {
    double s = 0.0;
    for (int i = 0; i < 5000000; i++) {
        double x = i * 0.000002;
        s += sin(x) * cos(x) + tan(x * 0.1) + atan2(x, 1.0 + x) + hypot(x, 2.0) + asin(sin(x) * 0.5);
    }
    printf("%lld\n", (long long)s);
    return 0;
}
