// C++ host of tests/export/geo.fdg: the header in C++, lambdas as callbacks through their context, std::thread.
#include "geo.h"
#include <atomic>
#include <cstdio>
#include <functional>
#include <string>
#include <thread>
#include <vector>

static std::string text(fl_str s) { return std::string(s.ptr, (size_t)s.len); }

// any C++ callable as a Fledge fn(int) -> int
static fl_fn_int__int wrap(std::function<int(int)> &f) {
    return fl_fn_int__int{ [](void *ctx, int32_t x) -> int32_t { return (*static_cast<std::function<int(int)> *>(ctx))(x); }, &f };
}

int main() {
    std::printf("add: %d\n", add(20, 22));
    std::vector<Vec3> ps = { { 1, 2, 3 }, { 4, 5, 6 } };
    scale_all(fl_arr_Vec3{ ps.data(), (int64_t)ps.size() }, 0.5f);
    std::printf("scale_all: %g %g %g\n", ps[1].x, ps[1].y, ps[1].z);
    std::string name = "C++";
    std::printf("greet: %s\n", text(greet(fl_str{ name.data(), (int64_t)name.size() })).c_str());
    int total = 0;
    std::function<int(int)> f = [&](int x) { total += x; return x + 1; };
    int r = apply(wrap(f), 10); // C++ leaves the order of arguments open: one call per statement
    std::printf("apply: %d total %d\n", r, total);
    fl_fn_int__int a = adder(100);
    std::printf("adder: %d\n", a.fn(a.ctx, 1));
    Body b = {};
    b.mass = 4;
    b.id = 3;
    b.shape = Shape_Capsule;
    Body h = heavier(b, b);
    std::printf("heavier: %d %g %d\n", h.id, h.mass, (int)h.shape);
    int32_t out = 0;
    int32_t st = parse_pos(fl_cstr("oops"), &out);
    std::printf("parse_pos: %d %s\n", st, geo_error());
    r = item(fl_arr_int{ nullptr, 0 }, 0);
    std::printf("item: %d %s\n", r, geo_error());

    std::atomic<int> bad{ 0 };
    std::vector<std::thread> ts;
    for (int t = 0; t < 6; t++)
        ts.emplace_back([t, &bad] {
            for (int i = 0; i < 5000; i++) {
                std::string n = std::to_string(t) + ":" + std::to_string(i);
                if (text(greet(fl_str{ n.data(), (int64_t)n.size() })) != "hello, " + n + "!") bad++;
                std::function<int(int)> g = [t](int x) { return x * t; };
                if (apply(wrap(g), i) != i * t * t) bad++;
                if (churn(10, t) != churn(10, t)) bad++;
            }
            geo_thread_end();
        });
    for (auto &t : ts) t.join();
    std::printf("threads: %d bad\n", bad.load());
    return 0;
}
