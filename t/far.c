/* A host that holds memory compiles small scripts to machine code: far GB SEED [ROUNDS] */
#include "fledge.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
static void *get(size_t n) { return VirtualAlloc(0, n, MEM_RESERVE, PAGE_NOACCESS); }
static void drop(void *p, size_t n) { (void)n; VirtualFree(p, 0, MEM_RELEASE); }
#else
#include <sys/mman.h>
#ifndef MAP_NORESERVE
#define MAP_NORESERVE 0
#endif
static void *get(size_t n) { void *p = mmap(0, n, PROT_NONE, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0); return p == MAP_FAILED ? 0 : p; }
static void drop(void *p, size_t n) { munmap(p, n); }
#endif
static unsigned long long z;
static unsigned rnd(unsigned n) { z = z * 6364136223846793005ull + 1442695040888963407ull; return (unsigned)(z >> 33) % n; }
static struct { void *p; size_t n; } b[200000];
int main(int c, char **v) {
    double gb = atof(v[1]); z = strtoull(v[2], 0, 10) * 7919 + 1;
    int rounds = c > 3 ? atoi(v[3]) : 40, nb = 0;
    size_t sum = 0;
    while (sum < gb * (1ull << 30) && nb < 190000) { size_t n = (size_t)65536 << rnd(10); b[nb].n = n; if ((b[nb].p = get(n))) nb++; sum += n; }
    for (int i = 0; i < nb; i++) if (rnd(100) < 3) { drop(b[i].p, b[i].n); b[i].p = 0; }
    char *src = malloc(20000), *e = 0;
    for (int r = 0; r < rounds; r++) {
        size_t at = 0;
        for (int f = 0; f < 20; f++) at += sprintf(src + at, "fn f%d(n: int) -> str {\n\tif n>%d {\n\t\treturn \"large %d\"\n\t}\n\treturn \"small %d \"+str(n)\n}\n", f, r, f, f);
        at += sprintf(src + at, "fn run(n: int) -> int {\n\tvar s = 0\n");
        for (int f = 0; f < 20; f++) at += sprintf(src + at, "\ts += len(f%d(n))\n", f);
        sprintf(src + at, "\treturn s\n}\n");
        fledge_context *cx = fledge_context_new();
        if (fledge_context_jit(cx, 1)) return 3;
        fledge_program *p = fledge_context_compile(cx, src, &e);
        if (!p) { printf("compile: %s\n", e); return 4; }
        if (!fledge_is_jit(p)) return 5;
        for (int k = 0; k < 20 && nb; k++) { int i = rnd(nb); if (b[i].p) { drop(b[i].p, b[i].n); b[i].p = 0; } else b[i].p = get(b[i].n); }
    }
    return 0;
}
