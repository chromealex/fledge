// Reading files in pieces for csv.open and csv.next (std/csv.fdg).
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);

#define CSV_PIECE (1 << 20)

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
// more is split again after the next piece. Each row's fields go to out, each followed by a zero byte, for
// fdg_csv_field. Lines are counted for the messages.
typedef struct {
    FILE *f;
    char *b, *out;
    size_t cap, i, n, ocap, on;
    size_t *at;
    int64_t k, acap, line;
    int eof;
    char err[96];
} csv_rd;

void *fdg_csv_file(const char *path) {
    tn_cap_path(path, 0);
    FILE *f = fopen(path, "rb");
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
    free(r->b); free(r->out); free(r->at); free(r);
}

const char *fdg_csv_field(void *p, int64_t i) {
    csv_rd *r = p;
    return r->out + r->at[i];
}

const char *fdg_csv_why(void *p) {
    return ((csv_rd *)p)->err;
}

// more of the file after b[i..n]: 1, 0 at its end, -1 for a zero byte, -2 for a read error or no memory
static int csv_more(csv_rd *r) {
    if (!r->f) return 0;
    if (r->i) { memmove(r->b, r->b + r->i, r->n - r->i); r->n -= r->i; r->i = 0; }
    if (r->cap - r->n < CSV_PIECE) {
        size_t cap = r->n + CSV_PIECE;
        char *b = realloc(r->b, cap);
        if (!b) return -2;
        r->b = b; r->cap = cap;
    }
    size_t got = fread(r->b + r->n, 1, CSV_PIECE, r->f);
    if (got == 0) {
        int bad = ferror(r->f);
        fclose(r->f);
        r->f = 0;
        return bad ? -2 : 0;
    }
    if (memchr(r->b + r->n, 0, got)) { fclose(r->f); r->f = 0; return -1; }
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
static int csv_end_field(csv_rd *r) {
    if (r->k == r->acap) {
        int64_t cap = r->acap ? r->acap * 2 : 16;
        size_t *a = realloc(r->at, sizeof *a * (size_t)cap);
        if (!a) return 0;
        r->at = a; r->acap = cap;
    }
    if (!csv_put(r, "", 0)) return 0;
    r->out[r->on++] = 0;
    return 1;
}
static int64_t csv_line_at(csv_rd *r, size_t to) {
    int64_t line = r->line;
    for (size_t j = r->i; j < to; j++) line += r->b[j] == '\n';
    return line;
}

// One row from b[i..n] as std/csv.fdg's row does: the number of fields, 0 when b has no row; *shrt is set when
// the row reached the end of b. -1 with err set for a bad quote, -2 without memory.
static int64_t csv_split(csv_rd *r, int *shrt) {
    const char *b = r->b;
    size_t n = r->n, i = r->i;
    r->k = 0; r->on = 0; *shrt = 0;
    while (i < n && (b[i] == '\n' || (b[i] == '\r' && i + 1 < n && b[i + 1] == '\n'))) i++;
    if (i >= n) { *shrt = 1; return 0; }
    for (;;) {
        size_t start = r->on;
        if (b[i] == '"') {
            i++;
            size_t from = i;
            for (;;) {
                const char *q = i < n ? memchr(b + i, '"', n - i) : 0;
                i = q ? (size_t)(q - b) : n;
                if (i >= n) {
                    if (r->f) { *shrt = 1; return 0; }
                    snprintf(r->err, sizeof r->err, "quote opened in line %lld is not closed", (long long)csv_line_at(r, from));
                    return -1;
                }
                if (i + 1 < n && b[i + 1] == '"') {
                    if (!csv_put(r, b + from, i + 1 - from)) return -2;
                    i += 2;
                    from = i;
                } else {
                    if (!csv_put(r, b + from, i - from)) return -2;
                    i++;
                    break;
                }
            }
            if (i < n && b[i] != ',' && b[i] != '\n' && !(b[i] == '\r' && i + 1 < n && b[i + 1] == '\n') && !(b[i] == '\r' && i + 1 == n)) {
                snprintf(r->err, sizeof r->err, "text after a closing quote in line %lld", (long long)csv_line_at(r, i));
                return -1;
            }
        } else {
            size_t from = i;
            while (i < n && b[i] != ',' && b[i] != '\n') i++;
            size_t end = i;
            if (end > from && b[end - 1] == '\r' && (i == n || b[i] == '\n')) end--;
            if (!csv_put(r, b + from, end - from)) return -2;
        }
        if (!csv_end_field(r)) return -2;
        r->at[r->k++] = start;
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
            size_t e = r->on;
            if (!csv_end_field(r)) return -2;
            r->at[r->k++] = e;
            break;
        }
    }
    r->line = csv_line_at(r, i);
    r->i = i;
    return r->k;
}

// The next row: its number of fields (fdg_csv_field gives them), 0 at the end, -1 after an error (fdg_csv_why).
int64_t fdg_csv_row(void *p) {
    csv_rd *r = p;
    if (r->err[0]) return -1;
    for (;;) {
        int shrt;
        size_t i = r->i;
        int64_t line = r->line;
        int64_t k = csv_split(r, &shrt);
        if (k == -2) { snprintf(r->err, sizeof r->err, "out of memory"); return -1; }
        if (k == -1) return -1;
        if (shrt && r->f) {
            r->i = i; r->line = line;
            int m = csv_more(r);
            if (m == -1) { snprintf(r->err, sizeof r->err, "zero byte in the file"); return -1; }
            if (m == -2) { snprintf(r->err, sizeof r->err, "cannot read the file: %s", strerror(errno)); return -1; }
            continue;
        }
        return k;
    }
}
