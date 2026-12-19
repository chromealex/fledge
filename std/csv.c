// Reading files in pieces for csv.open and csv.next (std/csv.fdg).
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);

#define CSV_PIECE (1 << 20)
static _Thread_local char *csv_buf;

void *fdg_csv_null(void) { return NULL; }

void *fdg_csv_open(const char *path) {
    tn_cap_path(path, 0);
    return fopen(path, "rb");
}

const char *fdg_csv_error(void) {
    return strerror(errno);
}

// Reads the next piece of up to 1 MB; it waits for fdg_csv_piece. 0 at the end, when the file is closed too;
// -1 for a zero byte in the file, -2 for a read error.
int64_t fdg_csv_read(void *f) {
    if (!csv_buf && !(csv_buf = malloc(CSV_PIECE + 1))) {
        int saved = errno;
        fclose((FILE *)f);
        errno = saved;
        return -2;
    }
    size_t n = fread(csv_buf, 1, CSV_PIECE, (FILE *)f);
    csv_buf[n] = 0;
    if (n == 0) {
        int bad = ferror((FILE *)f);
        int saved = errno;
        fclose((FILE *)f);
        errno = saved;
        return bad ? -2 : 0;
    }
    if (memchr(csv_buf, 0, n)) {
        fclose((FILE *)f);
        return -1;
    }
    return (int64_t)n;
}

const char *fdg_csv_piece(void) {
    return csv_buf;
}

_Bool fdg_csv_is_null(void *p) {
    return p == 0;
}
