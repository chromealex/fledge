// C side of the standard module `sqlite` (std/sqlite.fdg). SQLite itself is called from Fledge with `extern fn`;
// these helpers only handle C memory and pointers. Only the C library here.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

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
