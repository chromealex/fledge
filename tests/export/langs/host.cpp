// The C interface from C++: the same calls as host.rs, host.swift and Host.cs; every host prints want.txt.
#include "geo.h"
#include <cstdio>
#include <cstring>
#include <string>

static std::string text(fl_str s) { return std::string(s.ptr, (size_t)s.len); }

int main() {
    std::printf("numbers: %d %lld %g\n", add(20, 22), (long long)mul_long(3000000000LL, 2), mix(1, 2.5, 1.0f, true));
    std::string name = "Жук";
    std::string g = text(greet(fl_str{ name.data(), (int64_t)name.size() })); // a copy: the text lives until the next call
    std::printf("text: %s %d\n", g.c_str(), (int)g.size() - 2);
    Body b = {};
    b.mass = 4;
    b.id = 3;
    b.shape = Shape_Capsule;
    Body h = heavier(b, b);
    std::printf("struct: %d %g %d\n", h.id, h.mass, (int)h.shape);
    Vec3 ps[2] = { { 1, 2, 3 }, { 4, 5, 6 } };
    scale_all(fl_arr_Vec3{ ps, 2 }, 0.5f); // changes the host's own memory
    std::printf("array: %g %g %g\n", ps[1].x, ps[1].y, ps[1].z);
    int32_t out = 0;
    int32_t st = parse_pos(fl_cstr("17"), &out);
    std::printf("value: %d %d\n", st, out);
    st = parse_pos(fl_cstr("oops"), &out);
    std::printf("error: %d %s\n", st, geo_error());
    item(fl_arr_int{ nullptr, 0 }, 0);
    const char *e = geo_error();
    std::printf("runtime error: %s\n", e && std::strstr(e, "\"FDG1001\"") ? "FDG1001" : "none");
    int total = 0;
    fl_fn_int__int f = { [](void *ctx, int32_t x) -> int32_t { *static_cast<int *>(ctx) += x; return x + 1; }, &total };
    int r = apply(f, 10);
    std::printf("callback: %d total %d\n", r, total);
    fl_fn_int__int a = adder(100);
    std::printf("function: %d\n", a.fn(a.ctx, 1));
    fl_str x = greet(fl_cstr("a"));
    geo_keep(); // x stays until geo_thread_end
    fl_str y = greet(fl_cstr("b"));
    std::printf("kept: %s %s\n", text(x).c_str(), text(y).c_str());
    int64_t n = 0;
    for (int i = 0; i < 500; i++) { // 400 MB, unless geo_thread_end frees them
        n += evens(200000).len;
        geo_keep();
        geo_thread_end();
    }
    std::printf("freed: %lld\n", (long long)n);
    return 0;
}
