// Reads the wall clock and the monotonic clock 10 million times each.
#include <stdio.h>
#include <time.h>
#ifdef __APPLE__
#define STEADY CLOCK_UPTIME_RAW // CLOCK_MONOTONIC goes back on macOS when the wall clock is corrected; Fledge and Rust read this one too
#else
#define STEADY CLOCK_MONOTONIC
#endif

int main(void) {
    long long last = 0;
    int recent = 0, ok = 0;
    for (int i = 0; i < 10000000; i++) {
        struct timespec t;
        clock_gettime(CLOCK_REALTIME, &t);
        recent += (long long)t.tv_sec * 1000 + t.tv_nsec / 1000000 > 1600000000000LL;
        clock_gettime(STEADY, &t);
        long long m = (long long)t.tv_sec * 1000000000 + t.tv_nsec;
        ok += m >= last;
        last = m;
    }
    printf("%d\n%d\n", recent, ok);
    return 0;
}
