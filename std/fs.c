// C side of the standard module `fs` (std/fs.fdg): folders, file details, copies, temporary files.
// Every function returns 0 (or a count) on success and -1 on failure; fdg_fs_error() then gives the reason.
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#ifdef _WIN32
// Windows (MinGW): no links, mkdir without mode bits, no mkdtemp; paths go through the ANSI functions
#define WIN32_LEAN_AND_MEAN
#include <direct.h>
#include <windows.h>
#define lstat stat
#define S_ISLNK(m) 0
#define mkdir(p, m) _mkdir(p)
static int fs_rename(const char *from, const char *to) {
    if (MoveFileExA(from, to, MOVEFILE_REPLACE_EXISTING | MOVEFILE_COPY_ALLOWED)) return 0;
    DWORD e = GetLastError();
    errno = e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND ? ENOENT : EACCES;
    return -1;
}
#define rename fs_rename
#endif
#ifndef O_BINARY
#define O_BINARY 0
#endif

// the runtime's check of capabilities (spec/permissions.md): stops the program unless it may read (0) or write (1)
// path; +2: the name itself, not what a link of that name leads to
void tn_cap_path(const char *path, int32_t how);

static _Thread_local char fs_err[256];
static _Thread_local char *fs_buf;
static _Thread_local size_t fs_len, fs_cap;

static int64_t fs_fail(void) {
    snprintf(fs_err, sizeof fs_err, "%s", strerror(errno));
    return -1;
}
const char *fdg_fs_error(void) { return fs_err; }

static int fs_add(const char *s, size_t n) {
    if (fs_len + n + 2 > fs_cap) {
        size_t cap = fs_cap ? fs_cap * 2 : 4096;
        while (cap < fs_len + n + 2) cap *= 2;
        char *b = realloc(fs_buf, cap);
        if (!b) return -1;
        fs_buf = b;
        fs_cap = cap;
    }
    memcpy(fs_buf + fs_len, s, n);
    fs_len += n;
    fs_buf[fs_len] = 0;
    return 0;
}

static int fs_cmp(const void *a, const void *b) { return strcmp(*(char *const *)a, *(char *const *)b); }

// The names in dir, sorted, without . and ..; fdg_fs_text() gives them with '/' in between (no name has one).
int64_t fdg_fs_list(const char *dir) {
    tn_cap_path(dir, 0);
    DIR *d = opendir(dir);
    if (!d) return fs_fail();
    char **names = 0;
    size_t n = 0, cap = 0;
    struct dirent *e;
    while ((e = readdir(d))) {
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        if (n == cap) {
            cap = cap ? cap * 2 : 64;
            char **x = realloc(names, cap * sizeof *names);
            if (!x) break;
            names = x;
        }
        names[n++] = strdup(e->d_name);
    }
    closedir(d);
    if (n) qsort(names, n, sizeof *names, fs_cmp); // names is null when the folder is empty
    fs_len = 0;
    fs_add("", 0);
    for (size_t i = 0; i < n; i++) {
        if (i) fs_add("/", 1);
        fs_add(names[i], strlen(names[i]));
        free(names[i]);
    }
    free(names);
    return (int64_t)n;
}

// The paths of all files below dir, at any depth, sorted per folder; links are not followed. Each is
// fdg_fs_item(i) after this. The number of paths, or -1 if dir cannot be read.
static _Thread_local char **fs_items;
static _Thread_local size_t fs_count, fs_room;

static int fs_walk(const char *dir, int top) {
    DIR *d = opendir(dir);
    if (!d) return top ? -1 : 0;
    struct ent { char *name; int folder; } *es = 0;
    size_t n = 0, cap = 0, dl = strlen(dir);
    struct dirent *e;
    while ((e = readdir(d))) {
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        if (n == cap) {
            cap = cap ? cap * 2 : 64;
            struct ent *x = realloc(es, cap * sizeof *es);
            if (!x) break;
            es = x;
        }
        size_t nl = strlen(e->d_name);
        char *p = malloc(dl + nl + 2);
        memcpy(p, dir, dl);
        size_t k = dl;
        if (dl && dir[dl - 1] != '/') p[k++] = '/';
        memcpy(p + k, e->d_name, nl + 1);
        int folder = 0;
#ifdef DT_DIR
        if (e->d_type == DT_DIR) folder = 1;
        else if (e->d_type == DT_UNKNOWN)
#endif
        {
            struct stat st;
            folder = !lstat(p, &st) && S_ISDIR(st.st_mode);
        }
        es[n].name = p;
        es[n++].folder = folder;
    }
    closedir(d);
    if (n) qsort(es, n, sizeof *es, fs_cmp);
    for (size_t i = 0; i < n; i++) {
        if (es[i].folder) {
            fs_walk(es[i].name, 0);
            free(es[i].name);
            continue;
        }
        if (fs_count == fs_room) {
            fs_room = fs_room ? fs_room * 2 : 1024;
            char **x = realloc(fs_items, fs_room * sizeof *fs_items);
            if (!x) { free(es[i].name); continue; }
            fs_items = x;
        }
        fs_items[fs_count++] = es[i].name;
    }
    free(es);
    return 0;
}

int64_t fdg_fs_walk(const char *dir) {
    tn_cap_path(dir, 0);
    for (size_t i = 0; i < fs_count; i++) free(fs_items[i]);
    fs_count = 0;
    if (fs_walk(dir, 1) < 0) return fs_fail();
    return (int64_t)fs_count;
}
const char *fdg_fs_item(int64_t i) { return i >= 0 && (size_t)i < fs_count ? fs_items[i] : ""; }

const char *fdg_fs_text(void) { return fs_buf ? fs_buf : ""; }

// out: size, modified (seconds), modified (nanoseconds), kind (1 file, 2 folder, 3 other), mode bits
int32_t fdg_fs_stat(const char *path, int64_t *out) {
    tn_cap_path(path, 0);
    struct stat st;
    if (stat(path, &st)) return (int32_t)fs_fail();
    out[0] = (int64_t)st.st_size;
#ifdef _WIN32
    out[1] = (int64_t)st.st_mtime;
    out[2] = 0;
#elif defined __APPLE__
    out[1] = (int64_t)st.st_mtimespec.tv_sec;
    out[2] = (int64_t)st.st_mtimespec.tv_nsec;
#else
    out[1] = (int64_t)st.st_mtim.tv_sec;
    out[2] = (int64_t)st.st_mtim.tv_nsec;
#endif
    out[3] = S_ISREG(st.st_mode) ? 1 : S_ISDIR(st.st_mode) ? 2 : 3;
    out[4] = (int64_t)(st.st_mode & 07777);
    return 0;
}

// Like mkdir -p: also the folders above; a folder that is already there is fine.
int32_t fdg_fs_mkdir(const char *path) {
    tn_cap_path(path, 1);
    size_t n = strlen(path);
    char *p = malloc(n + 1);
    if (!p) return (int32_t)fs_fail();
    memcpy(p, path, n + 1);
    for (size_t i = 1; i <= n; i++) {
        if (p[i] == '/' || p[i] == 0) {
            char c = p[i];
            p[i] = 0;
            struct stat st;
            if (mkdir(p, 0777) && (errno != EEXIST || stat(p, &st) || !S_ISDIR(st.st_mode))) {
                if (errno == EEXIST) errno = ENOTDIR;
                free(p);
                return (int32_t)fs_fail();
            }
            p[i] = c;
        }
    }
    free(p);
    return 0;
}

int32_t fdg_fs_unlink(const char *path) { tn_cap_path(path, 3); return unlink(path) ? (int32_t)fs_fail() : 0; }
int32_t fdg_fs_rmdir(const char *path) { tn_cap_path(path, 3); return rmdir(path) ? (int32_t)fs_fail() : 0; }
// Writes n bytes of text to path, replacing the file (append 0) or adding to its end (append 1); creates it.
int32_t fdg_fs_write(const char *path, const char *text, int64_t n, int32_t append) {
    tn_cap_path(path, 1);
    int f = open(path, O_WRONLY | O_CREAT | O_BINARY | (append ? O_APPEND : O_TRUNC), 0666);
    if (f < 0) return (int32_t)fs_fail();
    for (int64_t w = 0; w < n;) {
        ssize_t x = write(f, text + w, (size_t)(n - w));
        if (x < 0) {
            if (errno == EINTR) continue;
            fs_fail();
            close(f);
            return -1;
        }
        w += x;
    }
    if (close(f) != 0) return (int32_t)fs_fail();
    return 0;
}
int32_t fdg_fs_rename(const char *from, const char *to) { tn_cap_path(from, 3); tn_cap_path(to, 3); return rename(from, to) ? (int32_t)fs_fail() : 0; }
// Is path a symbolic link? Folders are removed and copied without following links.
int32_t fdg_fs_is_link(const char *path) {
    tn_cap_path(path, 2);
    struct stat st;
    return lstat(path, &st) == 0 && S_ISLNK(st.st_mode);
}

int32_t fdg_fs_copy(const char *from, const char *to) {
    tn_cap_path(from, 0);
    tn_cap_path(to, 1);
    int a = open(from, O_RDONLY | O_BINARY);
    if (a < 0) return (int32_t)fs_fail();
    struct stat st;
    fstat(a, &st);
    int b = open(to, O_WRONLY | O_CREAT | O_TRUNC | O_BINARY, st.st_mode & 0777);
    if (b < 0) {
        fs_fail();
        close(a);
        return -1;
    }
    static _Thread_local char buf[1 << 16];
    for (;;) {
        ssize_t k = read(a, buf, sizeof buf);
        if (k == 0) break;
        if (k < 0) {
            if (errno == EINTR) continue;
            goto bad;
        }
        for (ssize_t w = 0; w < k;) {
            ssize_t x = write(b, buf + w, (size_t)(k - w));
            if (x < 0) {
                if (errno == EINTR) continue;
                goto bad;
            }
            w += x;
        }
    }
    close(a);
    if (close(b)) return (int32_t)fs_fail();
    return 0;
bad:
    fs_fail();
    close(a);
    close(b);
    return -1;
}

// A new empty file or folder in the temporary folder; fdg_fs_text() gives its path.
int32_t fdg_fs_temp(int32_t folder) {
    const char *dir = getenv("TMPDIR");
#ifdef _WIN32
    if (!dir || !*dir) dir = getenv("TEMP");
    if (!dir || !*dir) dir = getenv("TMP");
    if (!dir || !*dir) dir = ".";
#else
    if (!dir || !*dir) dir = "/tmp";
#endif
    tn_cap_path(dir, 1);
    size_t n = strlen(dir);
    while (n > 1 && dir[n - 1] == '/') n--;
    fs_len = 0;
    fs_add(dir, n);
    fs_add("/fledge-XXXXXX", 14);
#ifdef _WIN32
    // a new name until one is free; _mktemp_s gives 26 names per pattern, so the pattern changes too
    char *x = fs_buf + fs_len - 6;
    for (int i = 0;; i++) {
        snprintf(x, 7, "%06x", (unsigned)((GetTickCount() * 2654435761u + (unsigned)i * 40503u + GetCurrentProcessId()) & 0xffffff));
        int r = folder ? _mkdir(fs_buf) : open(fs_buf, O_WRONLY | O_CREAT | O_EXCL | O_BINARY, 0600);
        if (r >= 0) {
            if (!folder) close(r);
            return 0;
        }
        if (errno != EEXIST || i > 1000) return (int32_t)fs_fail();
    }
#elif defined(__wasi__)
    // WASI has no mkdtemp: random names until one is free
    char *x = fs_buf + fs_len - 6;
    for (int i = 0;; i++) {
        snprintf(x, 7, "%06x", (unsigned)(arc4random() & 0xffffff));
        int r = folder ? mkdir(fs_buf, 0700) : open(fs_buf, O_WRONLY | O_CREAT | O_EXCL, 0600);
        if (r >= 0) {
            if (!folder) close(r);
            return 0;
        }
        if (errno != EEXIST || i > 1000) return (int32_t)fs_fail();
    }
#else
    if (folder) {
        if (!mkdtemp(fs_buf)) return (int32_t)fs_fail();
    } else {
        int fd = mkstemp(fs_buf);
        if (fd < 0) return (int32_t)fs_fail();
        close(fd);
    }
    return 0;
#endif
}

// ---------- lines of a file, one by one (fs.lines, fs.next) ----------
typedef struct {
    FILE *f;
    char *b;
    size_t cap, i, n;
} fs_lines;

void *fdg_fs_lines(const char *path) {
    tn_cap_path(path, 0);
    FILE *f = fopen(path, "rb");
    if (!f) { fs_fail(); return 0; }
    fs_lines *l = calloc(1, sizeof *l);
    if (!l) { fclose(f); errno = ENOMEM; fs_fail(); return 0; }
    l->f = f;
    return l;
}

void fdg_fs_lines_close(void *p) {
    fs_lines *l = p;
    if (!l) return;
    if (l->f) fclose(l->f);
    free(l->b);
    free(l);
}

static _Thread_local const char *fs_line;

// The next line, without its "\n" or "\r\n", for fdg_fs_line: its length; -1 at the end, -2 for a read error,
// -3 for a zero byte in the line.
int64_t fdg_fs_next_line(void *p) {
    fs_lines *l = p;
    for (;;) {
        char *nl = l->i < l->n ? memchr(l->b + l->i, '\n', l->n - l->i) : 0;
        if (nl || (!l->f && l->i < l->n)) {
            size_t end = nl ? (size_t)(nl - l->b) : l->n;
            size_t from = l->i;
            l->i = nl ? end + 1 : end;
            if (end > from && l->b[end - 1] == '\r') end--;
            l->b[end] = 0; // room: the '\n', or the byte kept free after n
            if (memchr(l->b + from, 0, end - from)) return -3;
            fs_line = l->b + from;
            return (int64_t)(end - from);
        }
        if (!l->f) return -1;
        if (l->i) { memmove(l->b, l->b + l->i, l->n - l->i); l->n -= l->i; l->i = 0; }
        if (l->cap - l->n < 65536 + 1) {
            size_t cap = l->cap ? l->cap * 2 : 65536 + 1;
            while (cap - l->n < 65536 + 1) cap *= 2;
            char *b = realloc(l->b, cap);
            if (!b) { errno = ENOMEM; fs_fail(); return -2; }
            l->b = b; l->cap = cap;
        }
        size_t got = fread(l->b + l->n, 1, l->cap - l->n - 1, l->f);
        if (got == 0) {
            int bad = ferror(l->f);
            fclose(l->f);
            l->f = 0;
            if (bad) { fs_fail(); return -2; }
        }
        l->n += got;
    }
}

const char *fdg_fs_line(void) { return fs_line; }
_Bool fdg_fs_null(void *p) { return p == 0; }
