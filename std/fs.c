// C side of the standard module `fs` (std/fs.fdg): folders, file details, copies, temporary files.
// Every function returns 0 (or a count) on success and -1 on failure; fdg_fs_error() then gives the reason.
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#ifndef _WIN32
#include <dirent.h>
#ifndef __wasi__
#include <sys/statvfs.h>
#endif
#include <unistd.h>
#ifdef __APPLE__
#include <ftw.h>
#include <sys/attr.h>
#include <sys/clonefile.h>
#if __has_include(<sys/vnode.h>)
#include <sys/vnode.h>
#else // the iOS SDK has no sys/vnode.h; the values of enum vtype that getattrlistbulk gives
#define VREG 1
#define VDIR 2
#endif
#endif
#else
// Windows: the functions of POSIX that are used below, for paths in UTF-8 of any length
#define WIN32_LEAN_AND_MEAN
#include <io.h>
#include <wchar.h>
#include <windows.h>
wchar_t *tn_wide(const char *path); // the runtime's: as UTF-16, 0 with errno if it is no UTF-8
static int fs_win(BOOL ok) { // 0, or -1 with errno
    if (ok) return 0;
    switch (GetLastError()) {
    case ERROR_FILE_NOT_FOUND: case ERROR_PATH_NOT_FOUND: case ERROR_INVALID_NAME: case ERROR_BAD_PATHNAME:
    case ERROR_BAD_NETPATH: case ERROR_BAD_NET_NAME: case ERROR_INVALID_DRIVE: errno = ENOENT; break;
    case ERROR_ALREADY_EXISTS: case ERROR_FILE_EXISTS: errno = EEXIST; break;
    case ERROR_DIR_NOT_EMPTY: errno = ENOTEMPTY; break;
    case ERROR_DIRECTORY: errno = ENOTDIR; break;
    case ERROR_DISK_FULL: case ERROR_HANDLE_DISK_FULL: errno = ENOSPC; break;
    case ERROR_FILENAME_EXCED_RANGE: errno = ENAMETOOLONG; break;
    case ERROR_NOT_ENOUGH_MEMORY: case ERROR_OUTOFMEMORY: errno = ENOMEM; break;
    default: errno = EACCES;
    }
    return -1;
}
static int fs_rename(const char *from, const char *to) {
    wchar_t *f = tn_wide(from), *t = f ? tn_wide(to) : 0;
    int r = t ? fs_win(MoveFileExW(f, t, MOVEFILE_REPLACE_EXISTING | MOVEFILE_COPY_ALLOWED)) : -1;
    int e = errno; free(f); free(t); errno = e;
    return r;
}
static int fs_path(const char *path, int what) { // 0 make a folder, 1 remove a folder, 2 remove a file
    wchar_t *w = tn_wide(path);
    int r = w ? fs_win(what == 0 ? CreateDirectoryW(w, 0) : what == 1 ? RemoveDirectoryW(w) : DeleteFileW(w)) : -1;
    int e = errno; free(w); errno = e;
    return r;
}
static int fs_open(const char *path, int flags, ...) {
    wchar_t *w = tn_wide(path);
    int f = w ? _wopen(w, flags, _S_IREAD | _S_IWRITE) : -1, e = errno;
    free(w); errno = e;
    return f;
}
struct fs_stat { int64_t st_size, st_mtime; int st_mode; };
static void fs_st(struct fs_stat *st, DWORD a, FILETIME t, DWORD high, DWORD low, const wchar_t *name) {
    st->st_size = a & FILE_ATTRIBUTE_DIRECTORY ? 0 : (int64_t)((uint64_t)high << 32 | low);
    st->st_mtime = (int64_t)(((uint64_t)t.dwHighDateTime << 32 | t.dwLowDateTime) / 10000000) - 11644473600;
    const wchar_t *dot = name ? wcsrchr(name, '.') : 0;
    int run = dot && (!_wcsicmp(dot, L".exe") || !_wcsicmp(dot, L".com") || !_wcsicmp(dot, L".bat") || !_wcsicmp(dot, L".cmd"));
    st->st_mode = a & FILE_ATTRIBUTE_DIRECTORY ? _S_IFDIR | 0777 : _S_IFREG | (a & FILE_ATTRIBUTE_READONLY ? 0444 : 0666) | (run ? 0111 : 0);
}
static int fs_hstat(HANDLE h, struct fs_stat *st, const wchar_t *name) {
    BY_HANDLE_FILE_INFORMATION i;
    if (GetFileType(h) != FILE_TYPE_DISK) { *st = (struct fs_stat){ .st_mode = _S_IFCHR | 0666 }; return 0; }
    if (!GetFileInformationByHandle(h, &i)) return fs_win(0);
    fs_st(st, i.dwFileAttributes, i.ftLastWriteTime, i.nFileSizeHigh, i.nFileSizeLow, name);
    return 0;
}
static int fs_stat(const char *path, struct fs_stat *st) { // of what a link leads to
    wchar_t *w = tn_wide(path);
    if (!w) return -1;
    HANDLE h = CreateFileW(w, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, 0, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, 0);
    int r;
    if (h != INVALID_HANDLE_VALUE) {
        r = fs_hstat(h, st, w);
        CloseHandle(h);
    } else { // one that the system keeps for itself still has its entry in the folder
        DWORD e = GetLastError();
        WIN32_FIND_DATAW d;
        HANDLE f = e == ERROR_SHARING_VIOLATION || e == ERROR_ACCESS_DENIED ? FindFirstFileW(w, &d) : INVALID_HANDLE_VALUE;
        if (f == INVALID_HANDLE_VALUE || d.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) { SetLastError(e); r = fs_win(0); }
        else { fs_st(st, d.dwFileAttributes, d.ftLastWriteTime, d.nFileSizeHigh, d.nFileSizeLow, w); r = 0; }
        if (f != INVALID_HANDLE_VALUE) FindClose(f);
    }
    int e = errno; free(w); errno = e;
    return r;
}
static int fs_fstat(int f, struct fs_stat *st) { return fs_hstat((HANDLE)_get_osfhandle(f), st, 0); }
// Whether path, which has no separator at its end, is a link: a symbolic link, a junction, a mounted volume, and every
// reparse point of a kind not known here. Known ones that hold their own contents are no links: files of OneDrive
// and the like (cloud), deduplicated and compressed files.
static int fs_tag_link(DWORD t) {
    return !((t & 0xffff0fff) == 0x9000001a || t == 0x80000021 || t == 0x80000013 || t == 0x80000017);
}
static int fs_win_link(const char *path) {
    wchar_t *w = tn_wide(path);
    if (!w) return errno != EINVAL; // no file has such a name
    DWORD a = GetFileAttributesW(w);
    int r = 0;
    if (a == INVALID_FILE_ATTRIBUTES) {
        DWORD e = GetLastError();
        r = e != ERROR_FILE_NOT_FOUND && e != ERROR_PATH_NOT_FOUND && e != ERROR_INVALID_NAME;
    } else if (a & FILE_ATTRIBUTE_REPARSE_POINT) {
        WIN32_FIND_DATAW d;
        HANDLE h = FindFirstFileW(w, &d);
        r = h == INVALID_HANDLE_VALUE || fs_tag_link(d.dwReserved0);
        if (h != INVALID_HANDLE_VALUE) FindClose(h);
    }
    free(w);
    return r;
}
struct fs_dirent { unsigned char d_type; char d_name[4 * MAX_PATH]; };
typedef struct { HANDLE h; int first; WIN32_FIND_DATAW d; struct fs_dirent e; } fs_dir;
static fs_dir *fs_opendir(const char *path) {
    struct fs_stat st;
    if (fs_stat(path, &st)) return 0;
    if ((st.st_mode & _S_IFMT) != _S_IFDIR) { errno = ENOTDIR; return 0; }
    size_t n = strlen(path);
    char *all = malloc(n + 3);
    fs_dir *d = calloc(1, sizeof *d);
    wchar_t *w = 0;
    if (all && d) {
        memcpy(all, path, n);
        strcpy(all + n, n && (path[n - 1] == '/' || path[n - 1] == '\\' || path[n - 1] == ':') ? "*" : "/*");
        w = tn_wide(all);
    } else errno = ENOMEM;
    if (w) {
        d->h = FindFirstFileW(w, &d->d);
        d->first = 1;
        if (d->h == INVALID_HANDLE_VALUE && GetLastError() != ERROR_FILE_NOT_FOUND) { fs_win(0); free(w); w = 0; }
    }
    int e = errno;
    if (!w) { free(d); d = 0; }
    free(w); free(all); errno = e;
    return d;
}
static struct fs_dirent *fs_readdir(fs_dir *d) {
    if (d->h == INVALID_HANDLE_VALUE) return 0; // a drive without any file
    if (!d->first && !FindNextFileW(d->h, &d->d)) {
        if (GetLastError() != ERROR_NO_MORE_FILES) fs_win(0);
        return 0;
    }
    d->first = 0;
    DWORD a = d->d.dwFileAttributes;
    d->e.d_type = a & FILE_ATTRIBUTE_DIRECTORY && !(a & FILE_ATTRIBUTE_REPARSE_POINT && fs_tag_link(d->d.dwReserved0)) ? 4 : 8;
    if (WideCharToMultiByte(CP_UTF8, 0, d->d.cFileName, -1, d->e.d_name, sizeof d->e.d_name, 0, 0) <= 0) { fs_win(0); return 0; }
    return &d->e;
}
static void fs_closedir(fs_dir *d) {
    if (d->h != INVALID_HANDLE_VALUE) FindClose(d->h);
    free(d);
}
// only to the end of this file: in a release build the C files of std are one unit
#pragma push_macro("DT_DIR")
#pragma push_macro("DT_UNKNOWN")
#undef DT_DIR
#undef DT_UNKNOWN
#define DT_DIR 4
#define DT_UNKNOWN 0
#define S_ISLNK(m) 0
#define DIR fs_dir
#define dirent fs_dirent
#define opendir fs_opendir
#define readdir fs_readdir
#define closedir fs_closedir
#define stat fs_stat
#define lstat fs_stat
#define fstat fs_fstat
#define open fs_open
#define rename fs_rename
#define mkdir(p, m) fs_path(p, 0)
#define rmdir(p) fs_path(p, 1)
#define unlink(p) fs_path(p, 2)
#endif
#ifndef O_BINARY
#define O_BINARY 0
#endif

// the runtime's check of capabilities (spec/permissions.md): stops the program unless it may read (0) or write (1)
// path; +2: the name itself, not what a link of that name leads to
void tn_cap_path(const char *path, int32_t how);
int32_t tn_caps_limited(void);

static _Thread_local char fs_err[256];
static _Thread_local char *fs_buf;
static _Thread_local size_t fs_len, fs_cap;

static _Thread_local int fs_errno;
static int64_t fs_fail(void) {
    fs_errno = errno;
    snprintf(fs_err, sizeof fs_err, "%s", strerror(errno));
    return -1;
}
const char *fdg_fs_error(void) { return fs_err; }
// the errno of the last failure, and the system's text of one
int32_t fdg_fs_errno(void) { return fs_errno; }
const char *fdg_fs_system(int32_t e) { return strerror(e); }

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

// A copy of path without separators at its end: "link/" names what the link leads to, but fs.remove is about the link.
static char *fs_bare(const char *path) {
    size_t n = strlen(path), least = 1;
    char *p = malloc(n + 1);
    if (!p) return NULL;
    memcpy(p, path, n + 1);
#ifdef _WIN32
    if (n > 2 && p[1] == ':') least = 3; // C:/
    while (n > least && (p[n - 1] == '/' || p[n - 1] == '\\')) p[--n] = 0;
#else
    while (n > least && p[n - 1] == '/') p[--n] = 0;
#endif
    return p;
}

static int fs_cmp(const void *a, const void *b) { return strcmp(*(char *const *)a, *(char *const *)b); }

// The next entry of d, or null at the end (errno 0) or for an error (errno).
static struct dirent *fs_next(DIR *d) {
    errno = 0;
    return readdir(d);
}

// The names in dir, sorted, without . and ..; fdg_fs_text() gives them with '/' in between (no name has one).
int64_t fdg_fs_list(const char *dir) {
    tn_cap_path(dir, 0);
    DIR *d = opendir(dir);
    if (!d) return fs_fail();
    char *local[64], **names = local;
    int bad;
    size_t n = 0, cap = sizeof local / sizeof local[0];
    struct dirent *e;
    while ((e = fs_next(d))) {
        if (e->d_name[0] == '.' &&
            (e->d_name[1] == 0 || (e->d_name[1] == '.' && e->d_name[2] == 0))) continue;
        if (n == cap) {
            if (cap > SIZE_MAX / 2 / sizeof *names) goto list_oom;
            size_t next = cap * 2;
            char **x = names == local ? malloc(next * sizeof *names) : realloc(names, next * sizeof *names);
            if (!x) goto list_oom;
            if (names == local) memcpy(x, local, n * sizeof *names);
            names = x;
            cap = next;
        }
        char *name = strdup(e->d_name);
        if (!name) goto list_oom;
        names[n++] = name;
    }
    bad = errno; // part of a folder is not given as all of it
    closedir(d);
    if (!bad) {
        qsort(names, n, sizeof *names, fs_cmp);
        fs_len = 0;
        if (fs_add("", 0)) bad = ENOMEM;
        for (size_t i = 0; i < n && !bad; i++)
            if ((i && fs_add("/", 1)) || fs_add(names[i], strlen(names[i]))) bad = ENOMEM;
    }
    goto list_end;
list_oom:
    closedir(d);
    bad = ENOMEM;
list_end:
    for (size_t i = 0; i < n; ++i) free(names[i]);
    if (names != local) free(names);
    errno = bad;
    return bad ? fs_fail() : (int64_t)n;
}

// Paths of entries are kept in blocks that never move (struct fs_path_block), one list for each folder of a walk.
static _Thread_local int fs_with_info; // the details of each file too
struct fs_path_block { struct fs_path_block *next; size_t used, cap; char data[]; };
// where fs_path_alloc takes room: the blocks of the folder of a walk that is being read
static _Thread_local struct fs_path_block **fs_into;
static void fs_blocks_free(struct fs_path_block *b) {
    while (b) { struct fs_path_block *x = b->next; free(b); b = x; }
}
static char *fs_path_alloc(size_t n) {
    struct fs_path_block **list = fs_into;
    struct fs_path_block *b = *list;
    if (!b || n > b->cap - b->used) {
        size_t cap = n > 16384 ? n : 16384;
        if (cap > SIZE_MAX - sizeof *b) { errno = ENOMEM; return NULL; }
        b = malloc(sizeof *b + cap);
        if (!b) return NULL;
        b->next = *list;
        b->used = 0;
        b->cap = cap;
        *list = b;
    }
    char *p = b->data + b->used;
    b->used += n;
    return p;
}


struct fs_entry { char *name; size_t len; int folder; int64_t info[5]; };
// out: size, modified (seconds), modified (nanoseconds), kind (1 file, 2 folder, 3 other), mode bits
static void fs_info(const struct stat *st, int64_t *out) {
    out[0] = (int64_t)st->st_size;
#ifdef _WIN32
    out[1] = (int64_t)st->st_mtime;
    out[2] = 0;
#elif defined __APPLE__
    out[1] = (int64_t)st->st_mtimespec.tv_sec;
    out[2] = (int64_t)st->st_mtimespec.tv_nsec;
#else
    out[1] = (int64_t)st->st_mtim.tv_sec;
    out[2] = (int64_t)st->st_mtim.tv_nsec;
#endif
    out[3] = S_ISREG(st->st_mode) ? 1 : S_ISDIR(st->st_mode) ? 2 : 3;
    out[4] = (int64_t)(st->st_mode & 07777);
}
static int fs_entry_cmp(const void *a, const void *b) {
    return strcmp(((const struct fs_entry *)a)->name, ((const struct fs_entry *)b)->name);
}

// The entries of one folder of a walk.
struct fs_entries { struct fs_entry local[64], *es; size_t n, cap; };
// A new entry for the name, its path made of dir and name; 0 when memory ran out (errno).
static struct fs_entry *fs_entry_add(struct fs_entries *l, const char *dir, size_t dl, const char *name, size_t nl) {
    size_t prefix = dl + (dl && dir[dl - 1] != '/');
    if (l->n == l->cap) {
        if (l->cap > SIZE_MAX / 2 / sizeof *l->es) { errno = ENOMEM; return 0; }
        size_t next = l->cap * 2;
        struct fs_entry *x = l->es == l->local ? malloc(next * sizeof *l->es) : realloc(l->es, next * sizeof *l->es);
        if (!x) { errno = ENOMEM; return 0; }
        if (l->es == l->local) memcpy(x, l->local, l->n * sizeof *l->es);
        l->es = x;
        l->cap = next;
    }
    if (nl >= SIZE_MAX - prefix) { errno = ENOMEM; return 0; }
    char *p = fs_path_alloc(prefix + nl + 1);
    if (!p) { errno = ENOMEM; return 0; }
    memcpy(p, dir, dl);
    if (prefix != dl) p[dl] = '/';
    memcpy(p + prefix, name, nl);
    p[prefix + nl] = 0;
    struct fs_entry *e = &l->es[l->n];
    e->name = p;
    e->len = prefix + nl;
    e->folder = 0;
    return e;
}
static void fs_entries_free(struct fs_entries *l) {
    if (l->es != l->local) free(l->es);
}

static void fs_entries_sort(struct fs_entries *l) {
    struct fs_entry *es = l->es;
    size_t n = l->n;
    if (n <= 16) {
        for (size_t i = 1; i < n; ++i) {
            struct fs_entry entry = es[i];
            size_t j = i;
            while (j && strcmp(es[j - 1].name, entry.name) > 0) {
                es[j] = es[j - 1];
                --j;
            }
            if (j != i) es[j] = entry;
        }
    } else {
        size_t i = 1;
        while (i < n && strcmp(es[i - 1].name, es[i].name) <= 0) ++i;
        if (i < n) qsort(es, n, sizeof *es, fs_entry_cmp);
    }
}
#ifdef __APPLE__
// fdg_fs_walk_info on macOS: getattrlistbulk gives the names of a folder with their details, many in one call, as
// fts and so nftw do; a stat for each file would take twice as long.
// The entries of dir with their details, sorted, into l (set up empty by the caller); a folder below that cannot
// be opened has none. -1 with errno, l freed, when dir is the top one and cannot be read, or on any other failure.
static int fs_read_bulk(const char *dir, size_t dl, int top, struct fs_entries *l) {
    int fd = open(dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (fd < 0) return top || errno == ENAMETOOLONG ? -1 : 0;
    struct attrlist al = {0};
    al.bitmapcount = ATTR_BIT_MAP_COUNT;
    al.commonattr = ATTR_CMN_RETURNED_ATTRS | ATTR_CMN_NAME | ATTR_CMN_OBJTYPE | ATTR_CMN_MODTIME | ATTR_CMN_ACCESSMASK;
    al.fileattr = ATTR_FILE_DATALENGTH;
    static _Thread_local char *buf;
    enum { SIZE = 65536 };
    if (!buf && !(buf = malloc(SIZE))) { close(fd); errno = ENOMEM; return -1; }
    int bad = 0;
    for (;;) {
        // the layout of each entry is fixed: attributes that it has not are there with zeros
        int k = getattrlistbulk(fd, &al, buf, SIZE, FSOPT_PACK_INVAL_ATTRS);
        if (k < 0) { bad = errno; break; }
        if (k == 0) break;
        char *p = buf;
        for (int i = 0; i < k; i++) {
            char *at = p;
            uint32_t len;
            attribute_set_t got;
            attrreference_t name;
            fsobj_type_t type;
            struct timespec when;
            uint32_t mode;
            off_t size;
            memcpy(&len, at, 4);
            at += 4;
            memcpy(&got, at, sizeof got);
            at += sizeof got;
            memcpy(&name, at, sizeof name);
            const char *nm = at + name.attr_dataoffset;
            at += sizeof name;
            memcpy(&type, at, sizeof type);
            at += sizeof type;
            memcpy(&when, at, sizeof when);
            at += sizeof when;
            memcpy(&mode, at, 4);
            at += 4;
            memcpy(&size, at, sizeof size);
            const char *entry_end = p + len;
            p = (char *)entry_end;
            if (!(got.commonattr & ATTR_CMN_NAME) || name.attr_length < 1) continue;
            size_t nl = strnlen(nm, (size_t)name.attr_length);
            if (nm[0] == '.' && (nl == 1 || (nl == 2 && nm[1] == '.'))) continue;
            struct fs_entry *e = fs_entry_add(l, dir, dl, nm, nl);
            if (!e) { bad = errno; break; }
            int all = (got.commonattr & (ATTR_CMN_OBJTYPE | ATTR_CMN_MODTIME | ATTR_CMN_ACCESSMASK)) ==
                (ATTR_CMN_OBJTYPE | ATTR_CMN_MODTIME | ATTR_CMN_ACCESSMASK);
            if (all && type == VDIR) e->folder = 1;
            else if (all && type == VREG && got.fileattr & ATTR_FILE_DATALENGTH) {
                e->info[0] = (int64_t)size;
                e->info[1] = (int64_t)when.tv_sec;
                e->info[2] = (int64_t)when.tv_nsec;
                e->info[3] = 1;
                e->info[4] = (int64_t)(mode & 07777);
            } else {
                // a link (fs.info gives what it leads to), something else, or details that are missing: stat
                struct stat st;
                if (fstatat(fd, e->name + e->len - nl, &st, 0)) {
                    struct stat ls;
                    // a folder whose link is not followed, as walk does; a file gone meanwhile is left out
                    if (fstatat(fd, e->name + e->len - nl, &ls, AT_SYMLINK_NOFOLLOW) || !S_ISDIR(ls.st_mode)) continue;
                    e->folder = 1;
                } else if (!S_ISLNK(st.st_mode) && type == VDIR) e->folder = 1;
                else fs_info(&st, e->info);
            }
            l->n++;
        }
        if (bad) break;
    }
    close(fd);
    if (bad) {
        fs_entries_free(l);
        errno = bad; // part of a folder is not given as all of it
        return -1;
    }
    fs_entries_sort(l);
    return 0;
}
#endif

// The entries of dir, sorted, into l (set up empty by the caller), as fs_read_bulk; with their details when
// fs_with_info is set.
static int fs_read(const char *dir, size_t dl, int top, struct fs_entries *l) {
    DIR *d = opendir(dir);
    // a path longer than the system takes (1024 bytes on macOS) is an error, not a folder left out: the files below
    // it could not be read, removed or copied by their paths either
    if (!d) return top || errno == ENAMETOOLONG ? -1 : 0;
    struct dirent *e;
    while ((e = fs_next(d))) {
        if (e->d_name[0] == '.' &&
            (e->d_name[1] == 0 || (e->d_name[1] == '.' && e->d_name[2] == 0))) continue;
        size_t nl = strlen(e->d_name);
        struct fs_entry *x = fs_entry_add(l, dir, dl, e->d_name, nl);
        if (!x) {
            closedir(d);
            fs_entries_free(l);
            errno = ENOMEM;
            return -1;
        }
        int folder = 0;
#ifdef DT_DIR
        if (e->d_type == DT_DIR) folder = 1;
        else if (e->d_type == DT_UNKNOWN)
#endif
        {
            struct stat st;
            folder = !lstat(x->name, &st) && S_ISDIR(st.st_mode);
        }
        if (!folder && fs_with_info) {
            // as fs.info: what a link leads to
            struct stat st;
#ifdef _WIN32
            if (stat(x->name, &st)) continue; // gone meanwhile, or no longer readable
#else
            if (fstatat(dirfd(d), e->d_name, &st, 0)) continue;
#endif
            fs_info(&st, x->info);
        }
        x->folder = folder;
        l->n++;
    }
    if (errno) { // part of a folder is not given as all of it
        int bad = errno;
        closedir(d);
        fs_entries_free(l);
        errno = bad;
        return -1;
    }
    closedir(d);
    fs_entries_sort(l);
    return 0;
}

// ---------- the files below a folder, one by one (fs.walk, fs.walk_info, fs.files) ----------
// The paths of all files below a folder, at any depth, sorted per folder, a folder's files where it stands among
// its names; links to folders are not followed, folders below that cannot be read are left out. Only the folders
// that the walk is in are in memory.
// A folder that is being gone through: its entries, sorted, with their paths in blocks of its own, and the next one.
struct fs_level { struct fs_entries l; struct fs_path_block *blocks; size_t i; };
typedef struct { struct fs_level *v; size_t n, cap; int info; } fs_files;

static void fs_level_end(struct fs_level *x) {
    fs_entries_free(&x->l);
    fs_blocks_free(x->blocks);
}
// The folder dir as the next level; -1 (errno) when the top one cannot be read or memory ran out.
static int fs_level_push(fs_files *w, const char *dir, size_t dl, int top) {
    if (w->n == w->cap) {
        size_t cap = w->cap ? w->cap * 2 : 8;
        struct fs_level *v = realloc(w->v, cap * sizeof *v);
        if (!v) { errno = ENOMEM; return -1; }
        // levels move: a level's entries in its own room (as long as it has not grown) move with it
        for (size_t j = 0; j < w->n; j++)
            if (v[j].l.cap == sizeof v[j].l.local / sizeof v[j].l.local[0]) v[j].l.es = v[j].l.local;
        w->v = v;
        w->cap = cap;
    }
    struct fs_level *x = &w->v[w->n];
    x->l.es = x->l.local;
    x->l.n = 0;
    x->l.cap = sizeof x->l.local / sizeof x->l.local[0];
    x->blocks = 0;
    x->i = 0;
    fs_into = &x->blocks;
    fs_with_info = w->info;
#ifdef __APPLE__
    int r = w->info ? fs_read_bulk(dir, dl, top, &x->l) : fs_read(dir, dl, top, &x->l);
#else
    int r = fs_read(dir, dl, top, &x->l);
#endif
    fs_with_info = 0;
    fs_into = 0;
    if (r < 0) {
        int bad = errno;
        fs_blocks_free(x->blocks);
        errno = bad;
        return -1;
    }
    w->n++;
    return 0;
}
// info: the details of each file too (walk_info, files), read with the folder
void *fdg_fs_files(const char *dir, int32_t info) {
    tn_cap_path(dir, 0);
    fs_files *w = calloc(1, sizeof *w);
    if (!w) { errno = ENOMEM; fs_fail(); return 0; }
    w->info = info;
    if (fs_level_push(w, dir, strlen(dir), 1) < 0) {
        fs_fail();
        free(w->v);
        free(w);
        return 0;
    }
    return w;
}
void fdg_fs_files_close(void *p) {
    fs_files *w = p;
    if (!w) return;
    while (w->n) fs_level_end(&w->v[--w->n]);
    free(w->v);
    free(w);
}
static _Thread_local const char *fs_file;
// The next file for fdg_fs_file, its details in out as fdg_fs_item_info gives them: 1; 0 at the end, -1 when
// memory ran out (errno). Its path stays until the next call.
int32_t fdg_fs_files_next(void *p, int64_t *out) {
    fs_files *w = p;
    while (w->n) {
        struct fs_level *x = &w->v[w->n - 1];
        if (x->i == x->l.n) {
            fs_level_end(x);
            w->n--;
            continue;
        }
        struct fs_entry *e = &x->l.es[x->i++];
        if (e->folder) {
            // a folder below that cannot be read is left out, as walk does
            if (fs_level_push(w, e->name, e->len, 0) < 0) { fs_fail(); return -1; }
            continue;
        }
        memcpy(out, e->info, sizeof e->info);
        fs_file = e->name;
        return 1;
    }
    return 0;
}
const char *fdg_fs_file(void) { return fs_file ? fs_file : ""; }

const char *fdg_fs_text(void) { return fs_buf ? fs_buf : ""; }

// out: size, modified (seconds), modified (nanoseconds), kind (1 file, 2 folder, 3 other), mode bits
int32_t fdg_fs_kind(const char *path) {
    tn_cap_path(path, 0);
    struct stat st;
    if (stat(path, &st)) return (int32_t)fs_fail();
    return S_ISREG(st.st_mode) ? 1 : S_ISDIR(st.st_mode) ? 2 : 3;
}

int32_t fdg_fs_stat(const char *path, int64_t *out) {
    tn_cap_path(path, 0);
    struct stat st;
    if (stat(path, &st)) return (int32_t)fs_fail();
    fs_info(&st, out);
    return 0;
}

// Like mkdir -p: also the folders above; a folder that is already there is fine.
int32_t fdg_fs_mkdir(const char *path) {
    tn_cap_path(path, 1);
    size_t n = strlen(path);
    char *p = malloc(n + 1);
    if (!p) return (int32_t)fs_fail();
    memcpy(p, path, n + 1);
    size_t i = 1;
#ifdef _WIN32
    for (char *q = p; *q; q++) if (*q == '\\') *q = '/';
    if (n > 1 && p[1] == ':') i = 3; // C:/ is there
    else if (p[0] == '/' && p[1] == '/') { // //server/share/ too
        for (i = 2; i < n && p[i] != '/'; i++) {}
        for (i++; i < n && p[i] != '/'; i++) {}
        i++;
    }
#endif
    for (; i <= n; i++) {
        if ((p[i] == '/' || p[i] == 0) && p[i - 1] != '/') {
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

// Removes a file or a link, also a link to a folder; what it leads to stays.
int32_t fdg_fs_unlink(const char *path) {
    char *p = fs_bare(path);
    if (!p) return (int32_t)fs_fail();
    tn_cap_path(p, 3);
#ifdef _WIN32
    wchar_t *w = tn_wide(p);
    DWORD a = w ? GetFileAttributesW(w) : INVALID_FILE_ATTRIBUTES;
    free(w);
    int bad = a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_DIRECTORY && fs_win_link(p) ? rmdir(p) : unlink(p);
#else
    int bad = unlink(p);
#endif
    if (bad) fs_fail();
    free(p);
    return bad ? -1 : 0;
}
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
// fs.read: up to n bytes of path from byte `at` on, written in place into the text that Fledge gets (fewer at
// the end of the file); fdg_fs_read_failed tells whether it failed (fs_err says why).
char *tn_module_room(int64_t n);
void tn_module_room_end(char *p, int64_t k);
static _Thread_local int fs_read_bad;
const char *fdg_fs_read(int64_t at, int64_t n, const char *path) {
    tn_cap_path(path, 0);
    fs_read_bad = 1;
    if (at < 0 || n < 0) { errno = EINVAL; fs_fail(); return ""; }
    int f = open(path, O_RDONLY | O_BINARY);
    if (f < 0) { fs_fail(); return ""; }
    struct stat st;
    if (fstat(f, &st) != 0) { fs_fail(); close(f); return ""; }
    if (S_ISDIR(st.st_mode)) { errno = EISDIR; fs_fail(); close(f); return ""; }
    // no more room than the file has, when its size is known
    if (S_ISREG(st.st_mode)) n = at >= (int64_t)st.st_size ? 0 : (n < (int64_t)st.st_size - at ? n : (int64_t)st.st_size - at);
#ifdef _WIN32
    if (_lseeki64(f, at, SEEK_SET) < 0) { fs_fail(); close(f); return ""; }
#else
    if (lseek(f, (off_t)at, SEEK_SET) < 0) { fs_fail(); close(f); return ""; }
#endif
    char *p = tn_module_room(n);
    int64_t k = 0;
    while (k < n) {
        ssize_t x = read(f, p + k, (size_t)(n - k > (1 << 30) ? 1 << 30 : n - k));
        if (x < 0) {
            if (errno == EINTR) continue;
            fs_fail(); close(f); tn_module_room_end(p, 0); return p;
        }
        if (x == 0) break;
        k += x;
    }
    close(f);
    tn_module_room_end(p, k);
    fs_read_bad = 0;
    return p;
}
int32_t fdg_fs_read_failed(void) { return fs_read_bad; }
// Bytes that the program can still write next to path.
int64_t fdg_fs_space(const char *path) {
    tn_cap_path(path, 0);
#ifdef _WIN32
    struct fs_stat st;
    if (fs_stat(path, &st)) return fs_fail();
    char *all = malloc(strlen(path) + 4);
    if (!all) { errno = ENOMEM; return fs_fail(); }
    strcpy(all, path);
    if ((st.st_mode & _S_IFMT) != _S_IFDIR) strcat(all, "/.."); // the call wants a folder
    wchar_t *w = tn_wide(all);
    free(all);
    if (!w) return fs_fail();
    ULARGE_INTEGER n;
    int r = fs_win(GetDiskFreeSpaceExW(w, &n, 0, 0)), e = errno;
    free(w); errno = e;
    return r ? fs_fail() : n.QuadPart > INT64_MAX ? INT64_MAX : (int64_t)n.QuadPart;
#elif defined(__wasi__)
    errno = ENOTSUP;
    return fs_fail();
#else
    struct statvfs v;
    if (statvfs(path, &v)) return fs_fail();
    uint64_t block = v.f_frsize ? v.f_frsize : v.f_bsize, n = v.f_bavail;
    return block && n > INT64_MAX / block ? INT64_MAX : (int64_t)(n * block);
#endif
}

// Writes what the system still holds of a file, or of the names in a folder, to the disk.
int32_t fdg_fs_sync(const char *path) {
    tn_cap_path(path, 1);
#ifdef _WIN32
    struct fs_stat st;
    if (fs_stat(path, &st)) return (int32_t)fs_fail();
    if ((st.st_mode & _S_IFMT) == _S_IFDIR) return 0; // NTFS keeps the names itself; a folder cannot be flushed
    wchar_t *w = tn_wide(path);
    if (!w) return (int32_t)fs_fail();
    HANDLE h = CreateFileW(w, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, 0, OPEN_EXISTING, 0, 0);
    int r = fs_win(h != INVALID_HANDLE_VALUE);
    if (!r) r = fs_win(FlushFileBuffers(h));
    int e = errno;
    if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
    free(w); errno = e;
    return r ? (int32_t)fs_fail() : 0;
#else
    int f = open(path, O_RDONLY | O_CLOEXEC | O_NONBLOCK); // a pipe does not make it wait
    if (f < 0) return (int32_t)fs_fail();
    int r;
#ifdef F_FULLFSYNC // fsync on macOS leaves it in the memory of the disk; not every file system has the other
    r = fcntl(f, F_FULLFSYNC);
    if (r < 0)
#endif
    do r = fsync(f); while (r < 0 && errno == EINTR);
    int e = errno;
    close(f); errno = e;
    return r < 0 ? (int32_t)fs_fail() : 0;
#endif
}

// Is path a link? Folders are removed without following links. -1 when its last part is `.` or `..`, which would lead
// through a link and cannot be removed anyway.
int32_t fdg_fs_is_link(const char *path) {
    char *p = fs_bare(path);
    if (!p) return (int32_t)fs_fail();
    size_t n = strlen(p), i = n;
    while (i && p[i - 1] != '/'
#ifdef _WIN32
           && p[i - 1] != '\\' && p[i - 1] != ':'
#endif
    ) i--;
    if (!strcmp(p + i, ".") || !strcmp(p + i, "..")) {
        free(p);
        errno = EINVAL;
        return (int32_t)fs_fail();
    }
    tn_cap_path(p, 2);
#ifdef _WIN32
    int link = fs_win_link(p);
#else
    struct stat st;
    int link = lstat(p, &st) == 0 && S_ISLNK(st.st_mode);
#endif
    free(p);
    return link;
}

// fs.remove of a folder that is no link: everything in it, links not followed, then itself. 0 when done; -1 when
// something could not be removed, with its path in fdg_fs_text(); 2 on Windows and WASI (no dup), where fs.fdg does it
// name by name.
#if !defined _WIN32 && !defined __wasi__
// The names in the folder fd, read before any is removed (a folder that changes while it is read may skip some).
static char *fs_names(int fd, size_t *n) {
    DIR *d = fdopendir(fd);
    if (!d) { close(fd); return 0; }
    size_t cap = 4096, k = 0;
    char *b = malloc(cap);
    struct dirent *e;
    errno = 0;
    while (b && (e = readdir(d))) {
        if (e->d_name[0] == '.' && (e->d_name[1] == 0 || (e->d_name[1] == '.' && e->d_name[2] == 0))) continue;
        size_t l = strlen(e->d_name) + 1;
        if (k + l > cap) {
            char *x = realloc(b, cap *= 2);
            if (!x) { free(b); b = 0; errno = ENOMEM; break; }
            b = x;
        }
        memcpy(b + k, e->d_name, l);
        k += l;
    }
    int bad = b ? errno : ENOMEM;
    closedir(d);
    if (bad) { free(b); errno = bad; return 0; }
    *n = k;
    return b;
}
// The folders that fs_rm_dir is in, from the top one down. Only the lowest FS_RM_OPEN of them keep their folder
// open (and the top one): a tree deeper than the open files a process may have is removed too, without recursion.
#define FS_RM_OPEN 32
struct fs_rm_level { int fd; char *names; size_t n, i, at; const char *name; };
// The open folder of level k; one that was closed is opened again from the nearest open one above it, a name at a
// time, never through a link. Of the levels opened on the way only the lowest FS_RM_OPEN stay open.
static int fs_rm_fd(struct fs_rm_level *v, size_t k) {
    size_t j = k;
    while (v[j].fd < 0) j--;
    for (j++; j <= k; j++) {
        v[j].fd = openat(v[j - 1].fd, v[j].name, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
        if (v[j].fd < 0) return -1;
        if (j - 1 > 0 && j - 1 + FS_RM_OPEN <= k) { close(v[j - 1].fd); v[j - 1].fd = -1; }
    }
    return v[k].fd;
}
// Removes the folder `name` of `parent` and everything in it; fs_buf has its path, for errors, at its end (at).
static int fs_rm_dir(int parent, const char *name, size_t at) {
    struct fs_rm_level *v = 0;
    size_t d = 0, cap = 0;
    int r = 0, top = parent;
    for (;;) {
        // go into the folder `name` of `parent`
        if (d == cap) {
            struct fs_rm_level *x = realloc(v, (cap = cap ? cap * 2 : 16) * sizeof *v);
            if (!x) { errno = ENOMEM; r = -1; break; }
            v = x;
        }
        int fd = openat(parent, name, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
        size_t n = 0;
        char *names = fd < 0 ? 0 : fs_names(dup(fd), &n);
        if (!names) { if (fd >= 0) { int bad = errno; close(fd); errno = bad; } r = -1; break; }
        v[d] = (struct fs_rm_level){ fd, names, n, 0, at, name };
        d++;
        if (d > FS_RM_OPEN + 1 && v[d - 1 - FS_RM_OPEN].fd >= 0) {
            close(v[d - 1 - FS_RM_OPEN].fd);
            v[d - 1 - FS_RM_OPEN].fd = -1;
        }
        // the next folder in it, or up when it is empty
        int down = 0;
        while (d && !down && !r) {
            struct fs_rm_level *x = &v[d - 1];
            if (x->i < x->n) {
                const char *e = x->names + x->i;
                x->i += strlen(e) + 1;
                fs_len = x->at;
                if (fs_add("/", 1) || fs_add(e, strlen(e))) { errno = ENOMEM; r = -1; break; }
                int f = fs_rm_fd(v, d - 1);
                struct stat st;
                if (f < 0) { r = -1; break; }
                if (fstatat(f, e, &st, AT_SYMLINK_NOFOLLOW)) { if (errno == ENOENT) continue; r = -1; break; }
                if (S_ISDIR(st.st_mode)) { parent = f; name = e; at = fs_len; down = 1; }
                else if (unlinkat(f, e, 0) && errno != ENOENT) r = -1;
                continue;
            }
            // empty: remove it from its parent
            if (x->fd >= 0) close(x->fd);
            x->fd = -1;
            fs_len = x->at;
            if (fs_buf) fs_buf[x->at] = 0;
            int p = d == 1 ? top : fs_rm_fd(v, d - 2);
            if (d > 1 && p < 0) { r = -1; break; }
            if (unlinkat(p, x->name, AT_REMOVEDIR)) r = -1;
            free(x->names);
            x->names = 0;
            d--;
        }
        if (!down || r) break;
    }
    int bad = errno;
    while (d) {
        d--;
        if (v[d].fd >= 0) close(v[d].fd);
        free(v[d].names);
    }
    free(v);
    errno = bad;
    return r;
}
#endif
int32_t fdg_fs_remove_tree(const char *path) {
    tn_cap_path(path, 3);
#if defined _WIN32 || defined __wasi__
    (void)path;
    return 2;
#else
    fs_len = 0;
    if (fs_add(path, strlen(path))) { errno = ENOMEM; return (int32_t)fs_fail(); }
    if (fs_rm_dir(AT_FDCWD, path, fs_len)) return (int32_t)fs_fail();
    return 0;
#endif
}

#ifdef _WIN32
// The file or folder that path leads to, only to ask about it; INVALID_HANDLE_VALUE if there is none.
static HANDLE fs_handle(const char *path) {
    wchar_t *w = tn_wide(path);
    HANDLE h = w ? CreateFileW(w, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, 0, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, 0) : INVALID_HANDLE_VALUE;
    free(w);
    return h;
}
#endif
// Whether both paths lead to one file or folder that is there: also through links and by another name of it.
static int fs_same(const char *a, const char *b) {
#ifdef _WIN32
    HANDLE x = fs_handle(a), y = fs_handle(b);
    BY_HANDLE_FILE_INFORMATION i, j;
    // some network drives give 0 for every file
    int r = x != INVALID_HANDLE_VALUE && y != INVALID_HANDLE_VALUE && GetFileInformationByHandle(x, &i) && GetFileInformationByHandle(y, &j)
        && (i.nFileIndexHigh || i.nFileIndexLow) && i.dwVolumeSerialNumber == j.dwVolumeSerialNumber && i.nFileIndexHigh == j.nFileIndexHigh && i.nFileIndexLow == j.nFileIndexLow;
    if (x != INVALID_HANDLE_VALUE) CloseHandle(x);
    if (y != INVALID_HANDLE_VALUE) CloseHandle(y);
    return r;
#else
    struct stat i, j;
    return !stat(a, &i) && !stat(b, &j) && i.st_ino && i.st_ino == j.st_ino && i.st_dev == j.st_dev;
#endif
}
static int fs_a_link(const char *path) {
#ifdef _WIN32
    return fs_win_link(path) > 0;
#else
    struct stat st;
    return lstat(path, &st) == 0 && S_ISLNK(st.st_mode);
#endif
}
int32_t fdg_fs_link_at(const char *path) {
    tn_cap_path(path, 0);
    return fs_a_link(path);
}
int32_t fdg_fs_rename(const char *from, const char *to) {
    tn_cap_path(from, 3);
    tn_cap_path(to, 3);
    // the system would put the link in the place of its own file: a link to itself, and the file is gone
    if (fs_a_link(from) && !fs_a_link(to) && fs_same(from, to)) {
        fs_errno = EINVAL;
        snprintf(fs_err, sizeof fs_err, "the first is a link to the second");
        return -1;
    }
    return rename(from, to) ? (int32_t)fs_fail() : 0;
}
// A second name for the file from; to must be free.
int32_t fdg_fs_link(const char *from, const char *to) {
    tn_cap_path(from, 3); // who may write to the new name may write to the file
    tn_cap_path(to, 3);
#ifdef _WIN32
    wchar_t *f = tn_wide(from), *t = f ? tn_wide(to) : 0;
    int r = t ? fs_win(CreateHardLinkW(t, f, 0)) : -1, e = errno;
    free(f); free(t); errno = e;
#elif defined(__wasi__)
    int r = link(from, to);
#else
    int r = linkat(AT_FDCWD, from, AT_FDCWD, to, AT_SYMLINK_FOLLOW); // of a link the file that it leads to, everywhere
#endif
    return r ? (int32_t)fs_fail() : 0;
}

// The whole path of what is at path, without links, `.` and `..`, in fdg_fs_text().
int32_t fdg_fs_real(const char *path) {
    tn_cap_path(path, 0);
    fs_len = 0;
#ifdef _WIN32
    HANDLE h = fs_handle(path);
    if (h == INVALID_HANDLE_VALUE) { fs_win(0); return (int32_t)fs_fail(); }
    DWORD most = 32768;
    wchar_t *w = malloc(most * sizeof *w);
    char *all = malloc(3 * most + 1);
    int bad = !w || !all ? ENOMEM : 0;
    if (!bad) {
        DWORD n = GetFinalPathNameByHandleW(h, w, most, 0);
        if (fs_win(n && n < most) || fs_win(WideCharToMultiByte(CP_UTF8, 0, w, -1, all, 3 * most + 1, 0, 0) > 0)) bad = errno;
    }
    CloseHandle(h);
    if (!bad) {
        char *p = all;
        if (!strncmp(p, "\\\\?\\UNC\\", 8)) { p += 6; *p = '\\'; } // \\?\UNC\server\share is \\server\share
        else if (!strncmp(p, "\\\\?\\", 4)) p += 4;
        for (char *q = p; *q; q++) if (*q == '\\') *q = '/';
        if (fs_add(p, strlen(p))) bad = ENOMEM;
    }
    free(w); free(all); errno = bad;
    return bad ? (int32_t)fs_fail() : 0;
#elif defined(__wasi__)
    errno = ENOTSUP;
    return (int32_t)fs_fail();
#else
    char *p = realpath(path, 0);
    if (!p) return (int32_t)fs_fail();
    int bad = fs_add(p, strlen(p));
    free(p);
    if (bad) { errno = ENOMEM; return (int32_t)fs_fail(); }
    return 0;
#endif
}

// Whether the folder from is to, or a folder above it; to need not be there yet.
int32_t fdg_fs_inside(const char *from, const char *to) {
    tn_cap_path(from, 0);
    tn_cap_path(to, 1);
    int r = 0;
    // the part of to that is there
    char *p = fs_bare(to);
    struct stat st;
    while (p && stat(p, &st)) {
        size_t n = strlen(p);
#ifdef _WIN32
        while (n && p[n - 1] != '/' && p[n - 1] != '\\') n--;
#else
        while (n && p[n - 1] != '/') n--;
#endif
        if (n == strlen(p)) { free(p); return 0; } // not even the root
        if (!n) { free(p); p = strdup("."); break; }
        p[n] = 0;
        char *q = fs_bare(p);
        free(p);
        p = q;
    }
    if (!p) return 0;
#ifdef _WIN32
    // the system's own names of both: that of from begins the other
    HANDLE x = fs_handle(from), y = fs_handle(p);
    DWORD n = 32768;
    wchar_t *a = malloc(n * sizeof *a), *b = malloc(n * sizeof *b);
    if (a && b && x != INVALID_HANDLE_VALUE && y != INVALID_HANDLE_VALUE) {
        DWORD i = GetFinalPathNameByHandleW(x, a, n, 0), j = GetFinalPathNameByHandleW(y, b, n, 0);
        if (i && a[i - 1] == '\\') i--; // a drive
        r = i && i < n && j < n && i <= j && !_wcsnicmp(a, b, i) && (i == j || b[i] == '\\');
    }
    free(a);
    free(b);
    if (x != INVALID_HANDLE_VALUE) CloseHandle(x);
    if (y != INVALID_HANDLE_VALUE) CloseHandle(y);
#else
    // up from there, `..` by `..`, to the root, which is its own parent
    struct stat top, up;
    fs_len = 0;
    if (!stat(from, &top) && top.st_ino && !stat(p, &st) && !fs_add(p, strlen(p))) for (;;) {
        if (st.st_ino == top.st_ino && st.st_dev == top.st_dev) { r = 1; break; }
        if (fs_add("/..", 3) || stat(fs_buf, &up) || (up.st_ino == st.st_ino && up.st_dev == st.st_dev)) break;
        st = up;
    }
#endif
    free(p);
    return r;
}

int32_t fdg_fs_copy(const char *from, const char *to) {
    tn_cap_path(from, 0);
    tn_cap_path(to, 1);
    if (fs_same(from, to)) { // opening it for the copy would empty it
        fs_errno = EINVAL;
        snprintf(fs_err, sizeof fs_err, "both are the same file");
        return -1;
    }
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

#ifdef __APPLE__
static int fs_plain(const char *path, const struct stat *st, int kind, struct FTW *at) {
    (void)path; (void)at;
    return !(kind == FTW_D && S_ISDIR(st->st_mode)) && !(kind == FTW_F && S_ISREG(st->st_mode));
}
#endif
// macOS: a folder of only folders and plain files becomes a clone (APFS: one call, the data shared until changed),
// as `cp -c` does, when to does not exist yet. 1 if done; 0 when the caller copies file by file: links (copy follows
// them), other kinds of files, another volume, limited capabilities, other systems.
int32_t fdg_fs_clone(const char *from, const char *to) {
#ifdef __APPLE__
    tn_cap_path(from, 0);
    tn_cap_path(to, 1);
    struct stat st;
    if (tn_caps_limited() || lstat(from, &st) || !S_ISDIR(st.st_mode) || lstat(to, &st) == 0 || errno != ENOENT) return 0;
    if (nftw(from, fs_plain, 64, FTW_PHYS) != 0) return 0;
    return clonefile(from, to, CLONE_NOFOLLOW) == 0;
#else
    (void)from; (void)to;
    return 0;
#endif
}

// A new empty file or folder in the temporary folder; fdg_fs_text() gives its path.
int32_t fdg_fs_temp(int32_t folder) {
#ifdef _WIN32
    static const wchar_t *const vars[] = { L"TMPDIR", L"TEMP", L"TMP" };
    char dir[4 * MAX_PATH] = "";
    for (int i = 0; i < 3 && !*dir; i++) {
        wchar_t v[MAX_PATH + 1];
        DWORD k = GetEnvironmentVariableW(vars[i], v, MAX_PATH + 1);
        if (!k || k > MAX_PATH || WideCharToMultiByte(CP_UTF8, 0, v, -1, dir, sizeof dir, 0, 0) <= 0) *dir = 0;
    }
    if (!*dir) strcpy(dir, ".");
#else
    const char *dir = getenv("TMPDIR");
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
        int r = folder ? mkdir(fs_buf, 0700) : open(fs_buf, O_WRONLY | O_CREAT | O_EXCL | O_BINARY, 0600);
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
    int fd = open(path, O_RDONLY | O_BINARY);
    if (fd < 0) { fs_fail(); return 0; }
#ifdef _WIN32
    FILE *f = _fdopen(fd, "rb");
#else
    FILE *f = fdopen(fd, "rb");
#endif
    if (!f) { fs_fail(); close(fd); return 0; }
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
            if (bad) fs_fail();
            fclose(l->f);
            l->f = 0;
            if (bad) return -2;
        }
        l->n += got;
    }
}

const char *fdg_fs_line(void) { return fs_line; }
_Bool fdg_fs_null(void *p) { return p == 0; }

#ifdef _WIN32
#undef S_ISLNK
#undef DIR
#undef dirent
#undef opendir
#undef readdir
#undef closedir
#undef stat
#undef lstat
#undef fstat
#undef open
#undef rename
#undef mkdir
#undef rmdir
#undef unlink
#pragma pop_macro("DT_DIR")
#pragma pop_macro("DT_UNKNOWN")
#endif
