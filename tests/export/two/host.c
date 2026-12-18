// Host of tests/export/two: a library of two files, linked together with libgeo.a (two Fledge runtimes).
#include "geo.h"
#include "main.h"
#include <stdio.h>

int main(void) {
    printf("twice: %lld\n", (long long)twice(21));
    printf("at: %d %d\n", at(1), at(5));
    printf("error: %s\n", main_error());
    printf("helper_len: %d\n", helper_len(fl_cstr("four")));
    printf("count_numbers: %d\n", count_numbers(fl_cstr("a1 b22 c333")));
    printf("geo add: %d, greet: %s\n", add(1, 2), greet(fl_cstr("two")).ptr);
    printf("geo error: %s\n", geo_error() ? geo_error() : "none");
    return 0;
}
