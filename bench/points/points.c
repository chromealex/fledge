// A million points {x, y, z, mass} in an array, moved K times; see points.fdg.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { double x, y, z, mass; } Point;

static Point moved(Point p, double dt) { return (Point){ p.x + dt * p.y, p.y - dt * p.x, p.z * 0.999 + dt, p.mass }; }
static Point weighted(Point p) { return (Point){ p.x * p.mass, p.y * p.mass, p.z * p.mass, p.mass }; }
static Point add(Point a, Point b) { return (Point){ a.x + b.x, a.y + b.y, a.z + b.z, a.mass + b.mass }; }
static double dist2(Point a, Point b) {
    double dx = a.x - b.x, dy = a.y - b.y, dz = a.z - b.z;
    return dx * dx + dy * dy + dz * dz;
}

int main(int argc, char **argv) {
    int n = argc > 1 ? atoi(argv[1]) : 1000000, k = argc > 2 ? atoi(argv[2]) : 50;
    Point *pts = malloc(sizeof(Point) * n);
    int64_t s = 42;
    for (int i = 0; i < n; i++) {
        s = (s * 1103515245 + 12345) % 2147483648;
        double x = (double)(s % 20000) / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        double y = (double)(s % 20000) / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        pts[i] = (Point){ x, y, (double)(s % 1000) / 100.0, 1.0 + (double)(i % 7) };
    }
    int near = 0;
    Point sum = { 0, 0, 0, 0 };
    for (int step = 0; step < k; step++) {
        sum = (Point){ 0, 0, 0, 0 };
        for (int i = 0; i < n; i++) {
            Point p = moved(pts[i], 0.01);
            pts[i] = p;
            sum = add(sum, weighted(p));
        }
        Point c = { sum.x / sum.mass, sum.y / sum.mass, sum.z / sum.mass, sum.mass };
        for (int i = 0; i < n; i++)
            if (dist2(pts[i], c) < 2500.0) near++;
    }
    printf("%d %d %d\n", near, (int)(sum.x / sum.mass * 1e6), (int)(sum.z / sum.mass * 1e6));
    free(pts);
    return 0;
}
