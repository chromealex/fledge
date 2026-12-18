// A million points {x, y, z, mass} in a vector, moved 50 times; see points.fdg.
#include <cstdint>
#include <iostream>
#include <vector>

struct Point { double x, y, z, mass; };

static Point moved(Point p, double dt) { return { p.x + dt * p.y, p.y - dt * p.x, p.z * 0.999 + dt, p.mass }; }
static Point weighted(Point p) { return { p.x * p.mass, p.y * p.mass, p.z * p.mass, p.mass }; }
static Point add(Point a, Point b) { return { a.x + b.x, a.y + b.y, a.z + b.z, a.mass + b.mass }; }
static double dist2(Point a, Point b) {
    double dx = a.x - b.x, dy = a.y - b.y, dz = a.z - b.z;
    return dx * dx + dy * dy + dz * dz;
}

int main() {
    const int n = 1000000;
    std::vector<Point> pts;
    pts.reserve(n);
    int64_t s = 42;
    for (int i = 0; i < n; i++) {
        s = (s * 1103515245 + 12345) % 2147483648;
        double x = double(s % 20000) / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        double y = double(s % 20000) / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        pts.push_back({ x, y, double(s % 1000) / 100.0, 1.0 + double(i % 7) });
    }
    int near = 0;
    Point sum{};
    for (int step = 0; step < 50; step++) {
        sum = {};
        for (auto &q : pts) {
            Point p = moved(q, 0.01);
            q = p;
            sum = add(sum, weighted(p));
        }
        Point c{ sum.x / sum.mass, sum.y / sum.mass, sum.z / sum.mass, sum.mass };
        for (const auto &p : pts)
            if (dist2(p, c) < 2500.0) near++;
    }
    std::cout << near << " " << int(sum.x / sum.mass * 1e6) << " " << int(sum.z / sum.mass * 1e6) << "\n";
}
