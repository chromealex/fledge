// Dynamic dispatch: 1e8 virtual calls of area() on 1000 shapes of 4 types in a pseudo-random order.
#include <cstdio>
#include <memory>
#include <vector>

struct Shape {
    virtual ~Shape() = default;
    virtual double area() const = 0;
};
struct Circle : Shape {
    double r;
    explicit Circle(double r) : r(r) {}
    double area() const override { return 3.14159 * r * r; }
};
struct Rect : Shape {
    double w, h;
    Rect(double w, double h) : w(w), h(h) {}
    double area() const override { return w * h; }
};
struct Square : Shape {
    double a;
    explicit Square(double a) : a(a) {}
    double area() const override { return a * a; }
};
struct Tri : Shape {
    double b, h;
    Tri(double b, double h) : b(b), h(h) {}
    double area() const override { return 0.5 * b * h; }
};

int main() {
    std::vector<std::unique_ptr<Shape>> shapes;
    long long seed = 12345;
    for (int i = 0; i < 1000; i++) {
        seed = (seed * 1103515245 + 12345) % 2147483648LL;
        double x = double(i % 10) + 1.0;
        long long k = seed / 65536 % 4;
        if (k == 0) shapes.push_back(std::make_unique<Circle>(x));
        else if (k == 1) shapes.push_back(std::make_unique<Rect>(x, 2.0));
        else if (k == 2) shapes.push_back(std::make_unique<Square>(x));
        else shapes.push_back(std::make_unique<Tri>(x, 3.0));
    }
    double total = 0.0;
    for (int rep = 0; rep < 100000; rep++)
        for (auto &s : shapes) total += s->area();
    printf("%.17g\n", total);
}
