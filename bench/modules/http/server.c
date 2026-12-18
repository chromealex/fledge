// The benchmark server in C: the same server as Fledge's (std/http.c), with handlers written in C, so the
// difference to Fledge is the cost of the Fledge handler. Built by run.py with the runtime of Fledge.
// Usage: server PORT [CERT KEY] (threads: FLEDGE_HTTP_THREADS)
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// the handler is a Fledge function value: a closure whose first word is the code, which gets the closure first
const char *fdg_http_serve(int32_t port, void *handler, void *options); // options 0: the defaults
void *tn_module_text(const char *s, int64_t n);
void *tn_module_struct(int64_t n);
void *tn_module_map(void);
void tn_module_map_set(void *m, void *k, void *v);
void tn_init(void);

static void *text(const char *s, size_t n) { return tn_module_text(s, (int64_t)n); }
static void *answer(const char *type, const char *body, size_t n) {
    void *r = tn_module_struct(20), *m = tn_module_map(), *b = text(body, n);
    tn_module_map_set(m, text("content-type", 12), text(type, strlen(type)));
    int32_t status = 200;
    memcpy(r, &m, 8);
    memcpy((char *)r + 8, &b, 8);
    memcpy((char *)r + 16, &status, 4);
    return r;
}
static void *handle(void *closure, void *req) {
    (void)closure;
    void *path, *url;
    memcpy(&url, (char *)req + 8, 8);
    memcpy(&path, (char *)req + 16, 8);
    int32_t pl; memcpy(&pl, path, 4);
    if (pl == 6 && memcmp((char *)path + 4, "/items", 6) == 0) {
        int32_t ul; memcpy(&ul, url, 4);
        char u[256];
        snprintf(u, sizeof u, "%.*s", ul, (char *)url + 4);
        char *q = strstr(u, "n=");
        int n = q ? atoi(q + 2) : 10;
        char *b = malloc(64 + (size_t)n * 96);
        size_t k = 0;
        b[k++] = '[';
        for (int i = 0; i < n; i++)
            k += (size_t)sprintf(b + k, "%s{\"id\":%d,\"name\":\"item %d\",\"price\":%.1f,\"tags\":[\"a\",\"b\"]}", i ? "," : "", i, i, i * 1.5);
        b[k++] = ']';
        void *r = answer("application/json", b, k);
        free(b);
        return r;
    }
    return answer("text/plain", "Hello, World!", 13);
}
int main(int argc, char **argv) {
    tn_init();
    static void *const closure = (void *)handle;
    // server PORT [CERT KEY]: with TLS, http.Options with cert and key (std/http.fdg: they sit at 24 and 32)
    void *o = 0;
    if (argc > 3) {
        o = tn_module_struct(48);
        void *c = text(argv[2], strlen(argv[2])), *k = text(argv[3], strlen(argv[3]));
        memcpy((char *)o + 24, &c, 8);
        memcpy((char *)o + 32, &k, 8);
    }
    puts(fdg_http_serve(atoi(argv[1]), (void *)&closure, o));
    return 1;
}
