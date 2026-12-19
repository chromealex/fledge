// C side of the standard module `sqlite` (std/sqlite.fdg). SQLite itself is called from Fledge with `extern fn`;
// these helpers only handle C memory and pointers. Only the C library here.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
void tn_cap_path(const char *path, int32_t how);
int32_t tn_caps_limited(void);
_Bool fdg_sqlite_limited(void) { return tn_caps_limited() != 0; }
// sqlite.open's file must be one the program may read and write; ":memory:", "" (a temporary database) and
// file: names with mode=memory touch no file of the program
void fdg_sqlite_allow(const char *path) {
    if (!*path || !strcmp(path, ":memory:") || (!strncmp(path, "file:", 5) && strstr(path, "mode=memory"))) return;
    char buf[4096];
    if (!strncmp(path, "file:", 5)) { // file:data.db?mode=ro, file:///abs/data.db
        const char *p = path + 5;
        if (!strncmp(p, "///", 3)) p += 2;
        else if (!strncmp(p, "//localhost/", 12)) p += 11;
        snprintf(buf, sizeof buf, "%.*s", (int)strcspn(p, "?#"), p);
        path = buf;
    }
    tn_cap_path(path, 0);
    tn_cap_path(path, 1);
}

void *fdg_sqlite_null(void) { return 0; }
_Bool fdg_sqlite_is_null(const void *p) { return p == 0; }
// SQLITE_TRANSIENT: SQLite copies the bound text at once
void *fdg_sqlite_transient(void) { return (void *)(intptr_t)-1; }
// A zero-terminated copy of sql that stays valid until it is freed, so that the tail of prepare points into it.
void *fdg_sqlite_dup(const char *s, int64_t n) {
    char *p = malloc((size_t)n + 1);
    if (p) { memcpy(p, s, (size_t)n); p[n] = 0; }
    return p;
}
// whether nothing but spaces, semicolons and comments is left at p
_Bool fdg_sqlite_blank(const char *p) {
    if (!p) return 1;
    for (;;) {
        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r' || *p == ';') p++;
        if (p[0] == '-' && p[1] == '-') { while (*p && *p != '\n') p++; continue; }
        if (p[0] == '/' && p[1] == '*') { const char *e = strstr(p + 2, "*/"); if (!e) return 1; p = e + 2; continue; }
        return *p == 0;
    }
}
void fdg_sqlite_copy(uint8_t *to, const void *from, int64_t n) { if (n > 0) memcpy(to, from, (size_t)n); }

// ---------- prepared statements of a database by SQL text ----------
// Kept here and not in a Fledge map of the Db, so that sqlite.run and sqlite.rows store nothing into the Db and a
// loop of them frees its texts each round. Up to SQ_KEEP statements; then the oldest makes room.
#define SQ_KEEP 200
typedef struct { uint64_t h; char *sql; size_t n; void *st; } sq_ent;
typedef struct { sq_ent e[SQ_KEEP]; int n; int last; } sq_cache;

static uint64_t sq_hash(const char *s, size_t n) {
    uint64_t h = 1469598103934665603ull;
    for (size_t i = 0; i < n; i++) { h ^= (uint8_t)s[i]; h *= 1099511628211ull; }
    return h;
}
static int sq_find(sq_cache *c, const char *s, size_t n, uint64_t h) {
    if (c->last < c->n && c->e[c->last].h == h && c->e[c->last].n == n && !memcmp(c->e[c->last].sql, s, n)) return c->last;
    for (int i = 0; i < c->n; i++)
        if (c->e[i].h == h && c->e[i].n == n && !memcmp(c->e[i].sql, s, n)) return c->last = i;
    return -1;
}
static void *sq_remove(sq_cache *c, int i) {
    void *st = c->e[i].st;
    free(c->e[i].sql);
    memmove(c->e + i, c->e + i + 1, sizeof *c->e * (size_t)(c->n - i - 1));
    c->n--;
    c->last = 0;
    return st;
}
void *fdg_sqlite_cache_new(void) { return calloc(1, sizeof(sq_cache)); }
void fdg_sqlite_cache_free(void *c) { free(c); }
// the statement of sql, or 0
void *fdg_sqlite_cache_get(void *p, const char *s, int64_t n) {
    sq_cache *c = p;
    int i = c ? sq_find(c, s, (size_t)n, sq_hash(s, (size_t)n)) : -1;
    return i < 0 ? 0 : c->e[i].st;
}
// takes the statement of sql out of the cache: 0 if it is not there
void *fdg_sqlite_cache_take(void *p, const char *s, int64_t n) {
    sq_cache *c = p;
    int i = c ? sq_find(c, s, (size_t)n, sq_hash(s, (size_t)n)) : -1;
    return i < 0 ? 0 : sq_remove(c, i);
}
// keeps st for sql; returns a statement to finalize (an old one that made room, or st when sql has one or no
// memory), or 0
void *fdg_sqlite_cache_put(void *p, const char *s, int64_t n, void *st) {
    sq_cache *c = p;
    uint64_t h = sq_hash(s, (size_t)n);
    if (!c || sq_find(c, s, (size_t)n, h) >= 0) return st;
    char *k = malloc((size_t)n + 1);
    if (!k) return st;
    memcpy(k, s, (size_t)n);
    void *old = c->n == SQ_KEEP ? sq_remove(c, 0) : 0;
    c->e[c->n++] = (sq_ent){h, k, (size_t)n, st};
    return old;
}
// takes any statement out: 0 when the cache is empty
void *fdg_sqlite_cache_pop(void *p) {
    sq_cache *c = p;
    return c && c->n ? sq_remove(c, c->n - 1) : 0;
}
