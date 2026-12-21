// Host of tests/objc/lib.fdg: the objects of earlier calls are released, also in a debug library, and so is the large
// data that callbacks made for arrays of those calls, whether the call ended well or with an error.
#include <stdio.h>
#include <sys/resource.h>
#include "lib.h"
int main(void) {
    long n = 0;
    for (int i = 0; i < 1000; i++) { fl_str s = turn(i); n += s.len; }
    lib_on_error(0, 0);
    for (int i = 0; i < 1000; i++) {
        if (grown(0) != 40000) return 1;
        grown(1);
        if (!lib_error()) return 2;
    }
    void *weak = 0;
    for (int i = 0; i < 40; i++) {
        int good = 0, r = lost(&weak, i, i % 2, &good);
        if (i % 2 ? r != 101 : r || good != 1) return 3;
        if (!gone(&weak)) return 4; // released when the callback ended, also by an error
    }
    struct rusage r;
    getrusage(RUSAGE_SELF, &r);
    fprintf(stderr, "peak %ld MB\n", (long)(r.ru_maxrss >> 20));
    printf("%ld\n", n);
    return 0;
}
