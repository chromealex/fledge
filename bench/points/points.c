// A million points as four columns x, y, z, mass, moved K times; see points.fdg.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    int n = argc > 1 ? atoi(argv[1]) : 1000000, k = argc > 2 ? atoi(argv[2]) : 50;
    double *x = malloc(sizeof(double) * n), *y = malloc(sizeof(double) * n), *z = malloc(sizeof(double) * n), *m = malloc(sizeof(double) * n);
    int64_t s = 42;
    for (int i = 0; i < n; i++) {
        s = (s * 1103515245 + 12345) % 2147483648;
        x[i] = (double)(s % 20000) / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        y[i] = (double)(s % 20000) / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        z[i] = (double)(s % 1000) / 100.0;
        m[i] = 1.0 + (double)(i % 7);
    }
    int near = 0;
    double sx = 0, sz = 0, sm = 0;
    for (int step = 0; step < k; step++) {
        double sy = 0;
        sx = sz = sm = 0;
        for (int i = 0; i < n; i++) {
            double x2 = x[i] + 0.01 * y[i], y2 = y[i] - 0.01 * x[i], z2 = z[i] * 0.999 + 0.01;
            x[i] = x2, y[i] = y2, z[i] = z2;
            sx += x2 * m[i], sy += y2 * m[i], sz += z2 * m[i], sm += m[i];
        }
        double cx = sx / sm, cy = sy / sm, cz = sz / sm;
        for (int i = 0; i < n; i++) {
            double dx = x[i] - cx, dy = y[i] - cy, dz = z[i] - cz;
            if (dx * dx + dy * dy + dz * dz < 2500.0) near++;
        }
    }
    printf("%d %d %d\n", near, (int)(sx / sm * 1e6), (int)(sz / sm * 1e6));
    free(x), free(y), free(z), free(m);
    return 0;
}
