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
