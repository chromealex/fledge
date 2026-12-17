// Parses a million times with offsets; prints the sum of their seconds.
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/times.txt", argc > 1 ? argv[1] : ".");
    FILE *f = fopen(path, "r");
    char line[128];
    long long sum = 0;
    while (fgets(line, sizeof line, f)) {
        struct tm d;
        memset(&d, 0, sizeof d);
        if (!strptime(line, "%Y-%m-%dT%H:%M:%S%z", &d)) return 1;
        long off = d.tm_gmtoff;
        sum += (long long)timegm(&d) - off;
    }
    fclose(f);
    printf("%lld\n", sum);
    return 0;
}
