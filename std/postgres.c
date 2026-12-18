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
