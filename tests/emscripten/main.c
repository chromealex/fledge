// tests/emscripten.sh: a program of emcc with the library page.fdg
#include <emscripten.h>
#include <stdio.h>
#include "page.h"

static fl_fn_int_f64__f64 page;
static double ask(int what, double x) { return page.fn(page.ctx, what, x); }

static void later(void *unused) {
    printf("after: %g calls, sum %g\n", ask(3, 0), ask(2, 0));
}

int main(void) {
    page = open_page(fl_cstr("caf\xc3\xa9"));
    page_keep();
    if (page_error()) printf("error: %s\n", page_error());
    double sum = 0;
    for (int i = 0; i < 1000; i++) sum = ask(0, i);
    printf("both ways: %g\n", sum);
    for (int i = 1; i <= 100; i++) ask(1, i);
    printf("before: %g calls\n", ask(3, 0));
    emscripten_async_call(later, 0, 0);
    return 0;
}
