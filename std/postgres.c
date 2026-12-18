// C side of the standard module `postgres` (std/postgres.fdg). libpq itself is called from Fledge with
// `extern fn`; these helpers only build the C array of parameter texts. Only the C library here.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>

// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
void tn_cap_net(const char *host, int32_t port, int32_t listen);
int32_t tn_caps_limited(void);
// Every host a connection may go to: postgresql://u@h1:5432,h2/db?host=h3, or host=h1,h2 port=5432 dbname=x.
// None named: PGHOST, else the local socket ("localhost").
static void pg_hosts(const char *s, size_t n, int32_t port) {
    for (size_t i = 0; i < n;) {
        size_t e = i;
        while (e < n && s[e] != ',') e++;
        char h[256];
        size_t k = e - i < sizeof h - 1 ? e - i : sizeof h - 1;
        memcpy(h, s + i, k); h[k] = 0;
        int32_t p = port;
        char *c = h[0] == '[' ? strchr(h, ']') : h;
        c = c ? strchr(c, ':') : 0;
        if (c) { *c = 0; p = atoi(c + 1); }
        tn_cap_net(*h && h[0] != '/' ? h : "localhost", p, 0);
        i = e + 1;
    }
}
void fdg_postgres_allow(const char *info) {
    if (!tn_caps_limited()) return;
    int32_t port = 5432;
    const char *pp = strstr(info, "port=");
    if (pp) port = atoi(pp + 5);
    int any = 0;
    const char *u = strstr(info, "://");
    if (u && (!strncmp(info, "postgres://", 11) || !strncmp(info, "postgresql://", 13))) {
        const char *a = u + 3, *e = a + strcspn(a, "/?#");
        const char *at = 0;
        for (const char *q = a; q < e; q++) if (*q == '@') at = q;
        if (at) a = at + 1;
        if (e > a) { pg_hosts(a, (size_t)(e - a), port); any = 1; }
    }
    for (const char *k = info; (k = strstr(k, "host")); k += 4) { // host=, hostaddr=
        if (k > info && k[-1] != ' ' && k[-1] != '?' && k[-1] != '&') continue;
        const char *v = k + 4;
        if (!strncmp(v, "addr", 4)) v += 4;
        while (*v == ' ') v++;
        if (*v != '=') continue;
        v++;
        while (*v == ' ') v++;
        pg_hosts(v, strcspn(v, " &#"), port);
        any = 1;
    }
    if (!any) {
        const char *env = getenv("PGHOST");
        pg_hosts(env && *env ? env : "localhost", strlen(env && *env ? env : "localhost"), port);
    }
}

void *fdg_postgres_null(void) { return 0; }
_Bool fdg_postgres_is_null(const void *p) { return p == 0; }
// n parameter texts, all NULL (SQL NULL) at first
void *fdg_postgres_params(int64_t n) { return calloc(n > 0 ? (size_t)n : 1, sizeof(char *)); }
void fdg_postgres_param(char **a, int64_t i, const char *s, int64_t n) {
    char *p = malloc((size_t)n + 1);
    if (!p) return; // stays NULL; libpq then sends NULL, and the error shows in the result
    memcpy(p, s, (size_t)n);
    p[n] = 0;
    a[i] = p;
}
void fdg_postgres_params_free(char **a, int64_t n) {
    for (int64_t i = 0; i < n; i++) free(a[i]);
    free(a);
}
// whether nothing but spaces, semicolons and comments follows the first `;` of sql
_Bool fdg_postgres_one(const char *p) {
    p = strchr(p, ';');
    if (!p) return 1;
    for (;;) {
        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r' || *p == ';') p++;
        if (p[0] == '-' && p[1] == '-') { while (*p && *p != '\n') p++; continue; }
        if (p[0] == '/' && p[1] == '*') { const char *e = strstr(p + 2, "*/"); if (!e) return 1; p = e + 2; continue; }
        return *p == 0;
    }
}

// ---------- names of the statements prepared on a connection, by SQL text ----------
// Kept here and not in a Fledge map of the Db, so that postgres.run and postgres.rows store nothing into the Db
// and a loop of them frees its texts each round. Statement k is named "fdg" k on the server.
typedef struct { uint64_t h; char *sql; size_t n; } pg_name;
typedef struct { pg_name *e; int64_t n, cap, last; } pg_names;

static uint64_t pg_hash(const char *s, size_t n) {
    uint64_t h = 1469598103934665603ull;
    for (size_t i = 0; i < n; i++) { h ^= (uint8_t)s[i]; h *= 1099511628211ull; }
    return h;
}
void *fdg_postgres_names_new(void) { return calloc(1, sizeof(pg_names)); }
void fdg_postgres_names_clear(void *p) {
    pg_names *c = p;
    if (!c) return;
    for (int64_t i = 0; i < c->n; i++) free(c->e[i].sql);
    c->n = 0; c->last = 0;
}
void fdg_postgres_names_free(void *p) {
    fdg_postgres_names_clear(p);
    if (p) free(((pg_names *)p)->e);
    free(p);
}
// the number of the statement of sql, or 0
int64_t fdg_postgres_names_get(void *p, const char *s, int64_t n) {
    pg_names *c = p;
    uint64_t h = pg_hash(s, (size_t)n);
    if (c->last < c->n && c->e[c->last].h == h && c->e[c->last].n == (size_t)n && !memcmp(c->e[c->last].sql, s, (size_t)n)) return c->last + 1;
    for (int64_t i = 0; i < c->n; i++)
        if (c->e[i].h == h && c->e[i].n == (size_t)n && !memcmp(c->e[i].sql, s, (size_t)n)) { c->last = i; return i + 1; }
    return 0;
}
// keeps sql as the next statement and returns its number; 0 without memory
int64_t fdg_postgres_names_add(void *p, const char *s, int64_t n) {
    pg_names *c = p;
    if (c->n == c->cap) {
        int64_t cap = c->cap ? c->cap * 2 : 8;
        pg_name *e = realloc(c->e, sizeof *e * (size_t)cap);
        if (!e) return 0;
        c->e = e; c->cap = cap;
    }
    char *k = malloc((size_t)n + 1);
    if (!k) return 0;
    memcpy(k, s, (size_t)n);
    c->e[c->n] = (pg_name){pg_hash(s, (size_t)n), k, (size_t)n};
    return ++c->n;
}
int64_t fdg_postgres_names_count(void *p) { return ((pg_names *)p)->n; }
