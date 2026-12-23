// For tools/order.sh: the functions in the order of their first call (sanitizer coverage at function level), as
// offsets in the binary, written at exit to the file $ORDER_OUT.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <dlfcn.h>
#include <string.h>
static void *pcs[1 << 20];
static int npc;
static const char *out;
static void dump(void) {
    if (!out) return;
    FILE *f = fopen(out, "a");
    if (!f) return;
    for (int i = 0; i < npc; i++) {
        Dl_info d;
        if (dladdr(pcs[i], &d)) fprintf(f, "%lx\n", (unsigned long)((char *)pcs[i] - (char *)d.dli_fbase));
    }
    fclose(f);
}
void __sanitizer_cov_trace_pc_guard_init(uint32_t *start, uint32_t *stop) {
    static uint32_t n;
    if (start == stop || *start) return;
    for (uint32_t *x = start; x < stop; x++) *x = ++n;
    if (!out) { out = getenv("ORDER_OUT"); atexit(dump); }
}
void __sanitizer_cov_trace_pc_guard(uint32_t *guard) {
    if (!*guard) return;
    *guard = 0;
    if (npc < (1 << 20)) pcs[npc++] = __builtin_return_address(0);
}
