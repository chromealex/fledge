// Compile this file twice to provide two different concrete types.
#include <stdio.h>
#include <stdlib.h>

#ifdef NO_QUERY
#ifdef _WIN32
__declspec(dllexport)
#endif
int unrelated(void) { return 1; }
#else
#include "adapter.h"

#ifdef SECOND
typedef struct { double bias; int32_t calls; } Adder;
typedef Adder State;
#else
typedef struct { int32_t calls; int64_t factor; } Multiplier;
typedef Multiplier State;
#endif

static void event(int c) {
    FILE *f = fopen("events", "ab");
    if (!f) abort();
    fputc(c, f);
    fclose(f);
}

static void *create(void) {
#ifdef FAIL_CREATE
    return NULL;
#else
    State *s = calloc(1, sizeof(*s));
    if (!s) return NULL;
#ifdef SECOND
    s->bias = 3;
    event('B');
#else
    s->factor = 2;
    event('A');
#endif
    return s;
#endif
}

static void destroy(void *object) {
#ifdef SECOND
    event('b');
#else
    event('a');
#endif
    free(object);
}

static int32_t apply(void *object, int64_t x, int64_t *result) {
    if (x <= 0 || x > INT32_MAX) return 0;
    State *s = object;
    if (s->calls == INT32_MAX) return 0;
    ++s->calls;
#ifdef SECOND
    *result = x + (int64_t)s->bias;
#else
    *result = x * s->factor;
#endif
    return 1;
}

static int32_t score(void *object, double x, int32_t n, double *result) {
    State *s = object;
#ifdef SECOND
    *result = x + s->bias + n;
#else
    *result = x * s->factor + n;
#endif
    return 1;
}

static int32_t count(void *object, int32_t *result) {
    *result = ((State *)object)->calls;
    return 1;
}

FDG_PLUGIN_EXPORT const FdgPlugin *fdg_plugin_query(void) {
    static FdgPlugin table = {
        FDG_PLUGIN_ABI, sizeof(FdgPlugin), FDG_PLUGIN_SIGNATURE,
        create, destroy, apply, score, count
    };
#ifdef BAD_VERSION
    table.version++;
#endif
#ifdef BAD_SIZE
    table.size--;
#endif
#ifdef BAD_SIGNATURE
    table.signature = "wrong";
#endif
#ifdef BAD_METHOD
    table.call_count = NULL;
#endif
    return &table;
}
#endif
