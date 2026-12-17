// Call overhead of C functions: `calls add N` or `calls text N`
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int64_t add(int64_t a, int64_t b);
int64_t text_len(const char *s);

int main(int argc, char **argv) {
    int64_t n = atoll(argv[2]), s = 0;
    if (!strcmp(argv[1], "add")) {
        for (int64_t i = 0; i < n; i++) s = add(s, i);
    } else {
        const char *t = "hello, fledge";
        for (int64_t i = 0; i < n; i++) s += text_len(t);
    }
    printf("%lld\n", (long long)s);
    return 0;
}
