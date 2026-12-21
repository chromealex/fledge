// Reading files in pieces for csv.open and csv.next (std/csv.fdg).
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);
#ifdef _WIN32
#include <wchar.h>
wchar_t *tn_wide(const char *path); // the runtime's: as UTF-16, 0 with errno if it is no UTF-8
static FILE *csv_fopen(const char *path, const char *how) { // paths are UTF-8
    wchar_t *w = tn_wide(path), m[4] = { (wchar_t)how[0], (wchar_t)how[1] };
    FILE *f = w ? _wfopen(w, m) : 0;
    int e = errno; free(w); errno = e;
    return f;
}
#else
#define csv_fopen fopen
#endif

#ifndef CSV_PIECE // tests/pieces.sh cuts files into other pieces
#define CSV_PIECE ((size_t)1 << 16)
#endif
// what went wrong, as std/csv.fdg has it in _bad
enum { CSV_QUOTE = 1, CSV_AFTER, CSV_ZERO, CSV_READ, CSV_MEMORY };

const char *fdg_csv_error(void) {
    return strerror(errno);
}

void *fdg_csv_none(void) {
    return 0;
}

_Bool fdg_csv_is_null(void *p) {
    return p == 0;
}

// ---------- rows of a file, split here (csv.open, csv.next) ----------
// The reader keeps what is left of the last piece in b[i..n]; a row that reaches the end of b while the file has
// more is split again after the next piece. A plain field stays in b, a quoted one goes to out without its
// quotes; at[j] and ln[j] say where field j is for fdg_csv_field (in out when at[j] has CSV_OUT). Lines are
// counted for the messages.
typedef struct {
    FILE *f;
    char *b, *out;
    size_t cap, i, n, ocap, on;
    size_t *at, *ln;
    int64_t k, acap, line;
    int64_t where; // of an error: its line, or errno
} csv_rd;

void *fdg_csv_file(const char *path) {
    tn_cap_path(path, 0);
    FILE *f = csv_fopen(path, "rb");
    if (!f) return 0;
    csv_rd *r = calloc(1, sizeof *r);
    if (!r) { fclose(f); return 0; }
    r->f = f;
    r->line = 1;
    return r;
}

void fdg_csv_close(void *p) {
    csv_rd *r = p;
    if (!r) return;
    if (r->f) fclose(r->f);
    free(r->b); free(r->out); free(r->at); free(r->ln); free(r);
}

// Field i of the row, written once into the text that Fledge gets (no strlen, no second copy); fields of 0 and 1
// byte go as constant texts, since Fledge has texts of its own for them.
char *tn_module_room(int64_t n);
#define CSV_OUT ((size_t)1 << (sizeof(size_t) * 8 - 1))
// the texts of one byte, for fields of one byte
#define CSV_1(n) { (char)(n) }
#define CSV_4(n) CSV_1(n), CSV_1(n + 1), CSV_1(n + 2), CSV_1(n + 3)
#define CSV_16(n) CSV_4(n), CSV_4(n + 4), CSV_4(n + 8), CSV_4(n + 12)
#define CSV_64(n) CSV_16(n), CSV_16(n + 16), CSV_16(n + 32), CSV_16(n + 48)
static const char csv_one[256][2] = { CSV_64(0), CSV_64(64), CSV_64(128), CSV_64(192) };
const char *fdg_csv_field(void *p, int64_t i) {
    csv_rd *r = p;
    size_t at = r->at[i], len = r->ln[i];
    const char *s = at & CSV_OUT ? r->out + (at & ~CSV_OUT) : r->b + at;
    if (len == 0) return "";
    if (len == 1) return csv_one[(unsigned char)s[0]];
    char *t = tn_module_room((int64_t)len);
    memcpy(t, s, len);
    return t;
}

// after an error: its line, or errno for CSV_READ; and the system's text of an errno
int64_t fdg_csv_where(void *p) {
    return ((csv_rd *)p)->where;
}
const char *fdg_csv_system(int32_t e) {
    return strerror(e);
}

// more of the file after b[i..n]: 1, 0 at its end, -CSV_ZERO, -CSV_READ or -CSV_MEMORY
static int csv_more(csv_rd *r) {
    if (!r->f) return 0;
    if (r->i) { memmove(r->b, r->b + r->i, r->n - r->i); r->n -= r->i; r->i = 0; }
    // a row longer than a piece is split again from its start, so the pieces grow with it: linear time in all
    size_t piece = CSV_PIECE;
    if (piece < r->n) piece = r->n;
    if (r->cap - r->n < piece) {
        size_t cap = r->n + piece;
        char *b = realloc(r->b, cap);
        if (!b) return -CSV_MEMORY;
        r->b = b; r->cap = cap;
    }
    size_t got = fread(r->b + r->n, 1, piece, r->f);
    if (got == 0) {
        int bad = ferror(r->f);
        r->where = errno;
        fclose(r->f);
        r->f = 0;
        return bad ? -CSV_READ : 0;
    }
    if (memchr(r->b + r->n, 0, got)) { fclose(r->f); r->f = 0; return -CSV_ZERO; }
    r->n += got;
    return 1;
}

static int csv_put(csv_rd *r, const char *s, size_t n) {
    if (r->on + n + 1 > r->ocap) {
        size_t cap = r->ocap ? r->ocap : 256;
        while (cap < r->on + n + 1) cap *= 2;
        char *o = realloc(r->out, cap);
        if (!o) return 0;
        r->out = o; r->ocap = cap;
    }
    memcpy(r->out + r->on, s, n);
    r->on += n;
    return 1;
}
// field k of the row: len bytes at at (in b, or in out with CSV_OUT)
static int csv_end_field(csv_rd *r, size_t at, size_t len) {
    if (r->k == r->acap) {
        int64_t cap = r->acap ? r->acap * 2 : 16;
        size_t *a = realloc(r->at, sizeof *a * (size_t)cap);
        if (!a) return 0;
        r->at = a;
        a = realloc(r->ln, sizeof *a * (size_t)cap);
        if (!a) return 0;
        r->ln = a; r->acap = cap;
    }
    r->at[r->k] = at; r->ln[r->k] = len; r->k++;
    return 1;
}
static int64_t csv_line_at(csv_rd *r, size_t to) {
    int64_t line = r->line;
    for (size_t j = r->i; j < to; j++) line += r->b[j] == '\n';
    return line;
}

// One row from b[i..n] as std/csv.fdg's row does: the number of fields, 0 when b has no row; *shrt is set when
// the row reached the end of b, and then nothing is taken from b while the file has more (but for empty lines).
// -CSV_QUOTE or -CSV_AFTER with the line in where for a bad quote, -CSV_MEMORY.
static int64_t csv_split(csv_rd *r, int *shrt) {
    const char *b = r->b;
    size_t n = r->n, i = r->i;
    r->k = 0; r->on = 0; *shrt = 0;
    while (i < n && (b[i] == '\n' || (b[i] == '\r' && i + 1 < n && b[i + 1] == '\n'))) r->line += b[i++] == '\n';
    r->i = i;
    if (i >= n) { *shrt = 1; return 0; }
    for (;;) {
        size_t at, len;
        if (b[i] == '"') {
            size_t start = r->on;
            i++;
            size_t from = i, open = i;
            for (;;) {
                const char *q = i < n ? memchr(b + i, '"', n - i) : 0;
                i = q ? (size_t)(q - b) : n;
                if (i >= n) {
                    if (r->f) { *shrt = 1; return 0; }
                    r->where = csv_line_at(r, open);
                    return -CSV_QUOTE;
                }
                if (i + 1 < n && b[i + 1] == '"') {
                    if (!csv_put(r, b + from, i + 1 - from)) return -CSV_MEMORY;
                    i += 2;
                    from = i;
                } else {
                    if (!csv_put(r, b + from, i - from)) return -CSV_MEMORY;
                    i++;
                    break;
                }
            }
            if (i < n && b[i] != ',' && b[i] != '\n' && !(b[i] == '\r' && i + 1 < n && b[i + 1] == '\n') && !(b[i] == '\r' && i + 1 == n)) {
                r->where = csv_line_at(r, i);
                return -CSV_AFTER;
            }
            at = start | CSV_OUT; len = r->on - start;
        } else {
            size_t from = i;
            while (i < n && b[i] != ',' && b[i] != '\n') i++;
            size_t end = i;
            if (end > from && b[end - 1] == '\r' && (i == n || b[i] == '\n')) end--;
            at = from; len = end - from;
        }
        if (!csv_end_field(r, at, len)) return -CSV_MEMORY;
        if (i >= n) { *shrt = 1; break; }
        char c = b[i++];
        if (c == '\r') {
            if (i >= n) *shrt = 1;
            if (i < n && b[i] == '\n') i++;
            break;
        }
        if (c == '\n') break;
        if (i >= n) {
            *shrt = 1;
            if (!csv_end_field(r, 0, 0)) return -CSV_MEMORY;
            break;
        }
    }
    if (*shrt && r->f) return 0;
    r->line = csv_line_at(r, i);
    r->i = i;
    return r->k;
}

// The next row: its number of fields (fdg_csv_field gives them), 0 at the end, below 0 after an error (fdg_csv_where).
int64_t fdg_csv_row(void *p) {
    csv_rd *r = p;
    for (;;) {
        int shrt;
        int64_t k = csv_split(r, &shrt);
        if (k < 0) return k;
        if (shrt && r->f) {
            int m = csv_more(r);
            if (m < 0) return m;
            continue;
        }
        return k;
    }
}
