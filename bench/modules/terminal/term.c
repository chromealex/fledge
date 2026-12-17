// terminal workloads in C with snprintf; see term.fdg.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static size_t strip_len(const char *s) {
    size_t n = 0;
    while (*s) {
        if (s[0] == 27 && s[1] == '[') {
            s += 2;
            while (*s && (*s < 64 || *s > 126)) s++;
            if (*s) s++;
        } else { n++; s++; }
    }
    return n;
}

int main(int argc, char **argv) {
    long n = atol(argv[2]), total = 0;
    char buf[256], bar[64];
    for (long i = 0; i < n; i++) {
        if (strcmp(argv[1], "style") == 0) {
            snprintf(buf, sizeof buf, "\x1b[32m\x1b[1mitem %ld\x1b[0m\x1b[0m \x1b[44m%ld\x1b[0m", i, i);
            total += strip_len(buf);
        } else {
            double part = n > 0 ? (double)i / n : 0;
            if (part > 1) part = 1;
            int full = (int)(part * 40);
            for (int k = 0; k < 40; k++) bar[k] = k < full ? '=' : ' ';
            bar[40] = 0;
            total += snprintf(buf, sizeof buf, "[%s] %3d%%", bar, (int)(part * 100));
        }
    }
    printf("%ld\n", total);
    return 0;
}
