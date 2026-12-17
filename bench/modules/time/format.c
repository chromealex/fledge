// Formats a million times in UTC; prints the total length and the last text.
#include <stdio.h>
#include <time.h>

int main(void) {
    long total = 0;
    char last[64];
    for (long long i = 0; i < 1000000; i++) {
        long long t = 1700000000000LL + i * 7919123;
        time_t s = (time_t)(t / 1000);
        struct tm d;
        gmtime_r(&s, &d);
        total += (long)strftime(last, sizeof last, "%Y-%m-%dT%H:%M:%S %a %b %j", &d);
    }
    printf("%ld\n%s\n", total, last);
    return 0;
}
