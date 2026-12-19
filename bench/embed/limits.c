/* What limits cost an embedded program: runs main() of a benchmark program N times in one process, without
 * limits or with every limit on (none of them reached), and prints the best time in seconds.
 * bench/embed/limits.py builds it and makes the table. Built against an older libfledge with -DNO_LIMITS. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "fledge.h"

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec + (double)t.tv_nsec * 1e-9;
}

int main(int argc, char **argv) {
    if (argc < 4) { fprintf(stderr, "usage: limits FILE.fdg off|on RUNS\n"); return 2; }
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 1;
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *src = malloc((size_t)n + 1);
    if (fread(src, 1, (size_t)n, f) != (size_t)n) return 1;
    src[n] = 0;
    char *err = 0;
#ifdef NO_LIMITS
    fledge_program *p = fledge_compile(src, &err);
#else
    fledge_context *cx = fledge_context_new();
    fledge_allow(cx, "all", 0);
    fledge_program *p = fledge_context_compile(cx, src, &err);
#endif
    if (!p) { fprintf(stderr, "%s\n", err); return 1; }
    fledge_set_stack(p, 64 << 20);
#ifndef NO_LIMITS
    if (strcmp(argv[2], "on") == 0) {
        fledge_set_memory(p, (uint64_t)16 << 30);
        fledge_set_steps(p, (uint64_t)1 << 60);
        fledge_set_time(p, (uint64_t)3600 * 1000000);
    }
#endif
    double best = 1e9;
    for (int i = 0, runs = atoi(argv[3]); i < runs; i++) {
        double t = now();
        if (fledge_call(p, "main", 0, 0, 0, &err)) { fprintf(stderr, "%s\n", err); return 1; }
        t = now() - t;
        if (t < best) best = t;
    }
    fflush(stdout);
    fprintf(stderr, "%.4f\n", best);
    return 0;
}
