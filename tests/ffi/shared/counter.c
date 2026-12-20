#include <stdint.h>
#include <stdlib.h>

// Sharing the object requires atomic updates. The owner joins before freeing it.
void *counter_open(void) {
    int32_t *p = calloc(1, sizeof *p);
    if (!p) abort();
    return p;
}
void counter_add(void *p, int32_t n) {
    __atomic_fetch_add((int32_t *)p, n, __ATOMIC_RELAXED);
}
int32_t counter_read(void *p) {
    return __atomic_load_n((int32_t *)p, __ATOMIC_RELAXED);
}
void counter_free(void *p) { free(p); }
