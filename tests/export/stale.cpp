// C++ host of tests/export/geo.fdg that keeps results too long, as a cache or a member would, without geo_keep().
// A debug library (`fledge build --lib`) must stop every such call with FDG1031; a release library does not check.
// `stale read` instead reads the bytes of an expired str: a debug library has made them unreadable (or 0xDB).
// `stale unchecked` passes only the expired str, which a release library reads without a crash.
#include "geo.h"
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

static int errors = 0;
static void report(const char *what) {
    const char *e = geo_error();
    if (e && std::strstr(e, "FDG1031")) errors++;
    std::printf("%s: %s\n", what, e ? e : "ok");
}

struct Cache {
    std::vector<fl_str> names; // results of greet, kept as they are: wrong
};

// the cases that crash a release library, which reads memory that is used again
static void more() {
    // an array, a pointer to one of its items (`T?` parameter) and a [str]
    fl_arr_int ev = evens(2000);
    fl_arr_str ws = words(fl_cstr("x y"));
    add(1, 1);
    add(1, 1);
    sum_f64(fl_arr_f64{ nullptr, 0 });
    std::printf("item: %d\n", item(ev, 3));
    report("array");
    half_or(&ev.ptr[1], 2);
    report("pointer");
    join_all(ws, fl_cstr(","));
    report("[str]");
    // a function value kept as a callback
    fl_fn_int__int f = adder(5);
    add(1, 1);
    greet(fl_cstr("c"));
    int32_t r = f.fn(f.ctx, 1);
    std::printf("callback: %d\n", r);
    report("function value");
}

int main(int argc, char **argv) {
    Cache c;
    c.names.push_back(greet(fl_cstr("a")));
    if (argc > 1 && std::strcmp(argv[1], "read") == 0) {
        add(1, 2);
        greet(fl_cstr("b")); // the call after next: the memory of the first greet is gone
        unsigned char b = (unsigned char)c.names[0].ptr[0];
        std::printf("read: %s\n", b == 0xDB ? "poison" : "unchecked");
        return b == 0xDB ? 3 : 0;
    }
    // valid: the result of the last call
    fl_str last = greet(fl_cstr("b"));
    greet(last);
    report("last result");
    // a str two calls old
    greet(c.names[0]);
    report("str");
    if (argc == 1) more();
    // right: keep, then the results stay until thread_end
    fl_str kept = greet(fl_cstr("k"));
    geo_keep();
    add(1, 1);
    greet(fl_cstr("d"));
    fl_str again = greet(kept);
    std::printf("kept: %.*s\n", (int)again.len, again.ptr);
    report("kept");
    geo_thread_end();
    std::printf("stale: %d\n", errors);
    return 0;
}
