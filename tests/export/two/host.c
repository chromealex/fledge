// Host of tests/export/two: a library of two files, linked together with libgeo.a (two Fledge runtimes).
#include "geo.h"
#include "main.h"
#include <stdio.h>

int main(void) {
    printf("twice: %lld\n", (long long)twice(21));
    int32_t a1 = at(1), a5 = at(5); // one call after the other: the error is of at(5)
    printf("at: %d %d\n", a1, a5);
    printf("error: %s\n", main_error());
    printf("helper_len: %d\n", helper_len(fl_cstr("four")));
    printf("count_numbers: %d\n", count_numbers(fl_cstr("a1 b22 c333")));
    int32_t three = add(1, 2);
    printf("geo add: %d, greet: %s\n", three, greet(fl_cstr("two")).ptr);
    printf("geo error: %s\n", geo_error() ? geo_error() : "none");
    return 0;
}
