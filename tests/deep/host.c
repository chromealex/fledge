/* A host that compiles and calls programs on a thread with a stack of 512 KB, the size macOS gives threads: deep code
 * works or is an error there too. tests/deep.sh builds it. Usage: host FILE... (a function `f() -> int` in each) */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include "fledge.h"

static void *work(void *path) {
    FILE *f = fopen(path, "rb");
    if (!f) return 0;
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    rewind(f);
    char *text = calloc(1, (size_t)n + 1), *err = 0;
    if (fread(text, 1, (size_t)n, f) != (size_t)n) return 0;
    fclose(f);
    fledge_program *p = fledge_compile(text, &err);
    if (!p) {
        printf("%.200s\n", err);
    } else {
        fledge_set_stack(p, 256 << 10);
        fledge_value r;
        if (fledge_call(p, "f", 0, 0, &r, &err)) printf("%.200s\n", err);
        else printf("%lld\n", (long long)r.i);
        fledge_free(p);
    }
    free(text);
    return 0;
}

int main(int argc, char **argv) {
    pthread_attr_t a;
    pthread_attr_init(&a);
    pthread_attr_setstacksize(&a, 512 << 10);
    for (int i = 1; i < argc; i++) {
        pthread_t t;
        if (pthread_create(&t, &a, work, argv[i])) return 1;
        pthread_join(t, 0);
    }
    return 0;
}
