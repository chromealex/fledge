// Host of tests/objc/lib.fdg: the objects of earlier calls are released, also in a debug library.
#include <stdio.h>
#include "lib.h"
int main(void) { long n = 0; for (int i = 0; i < 1000; i++) { fl_str s = turn(i); n += s.len; } printf("%ld\n", n); return 0; }
