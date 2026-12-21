#!/bin/bash
# std/fs.c when the system fails in the middle of a folder, or has no memory: an error, not a shorter list.
# Usage: tests/fs_errors.sh (needs a C compiler, no fledge)
here=$(cd "$(dirname "$0")" && pwd)
case "$(uname -s)" in MINGW* | MSYS*) echo "SKIP fs_errors: the test replaces readdir of POSIX"; exit 0 ;; esac
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/t/a/b" && touch "$dir/t/1" "$dir/t/2" "$dir/t/3" "$dir/t/a/4" "$dir/t/a/b/5"
cat > "$dir/test.c" <<'C'
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
static int reads = -1, allocs = -1; // how many more work; -1: all
static struct dirent *t_readdir(DIR *d) {
    if (reads == 0) { errno = EIO; return 0; }
    if (reads > 0) reads--;
    return readdir(d);
}
static int none(void) {
    if (allocs == 0) { errno = ENOMEM; return 1; }
    if (allocs > 0) allocs--;
    return 0;
}
static void *t_realloc(void *p, size_t n) { return none() ? 0 : realloc(p, n); }
static char *t_strdup(const char *s) { return none() ? 0 : strdup(s); }
#undef strdup
#define readdir t_readdir
#define realloc t_realloc
#define strdup t_strdup
#include FS_C
void tn_cap_path(const char *path, int32_t how) { (void)path; (void)how; }
int32_t tn_caps_limited(void) { return 0; }
static char room_buf[1 << 16];
char *tn_module_room(int64_t n) { return n < (int64_t)sizeof room_buf ? room_buf : malloc((size_t)n + 1); }
void tn_module_room_end(char *p, int64_t k) { p[k] = 0; }
// fs.walk: the number of files, or -1
static int64_t walk(const char *dir) {
    void *w = fdg_fs_files(dir, 0);
    if (!w) return -1;
    int64_t info[5], n = 0;
    int r;
    while ((r = fdg_fs_files_next(w, info)) > 0) n++;
    fdg_fs_files_close(w);
    return r < 0 ? -1 : n;
}
static int bad;
static void is(const char *what, int at, int64_t got, int64_t want, const char *why) {
    if (got == want && (!why || !strcmp(fdg_fs_error(), why))) return;
    printf("FAIL %s %d: %lld (%s), not %lld\n", what, at, (long long)got, fdg_fs_error(), (long long)want);
    bad = 1;
}
int main(int argc, char **argv) {
    (void)argc;
    char io[64], mem[64];
    snprintf(io, sizeof io, "%s", strerror(EIO));
    snprintf(mem, sizeof mem, "%s", strerror(ENOMEM));
    for (int k = 0; k < 5; k++) { allocs = k; is("list, memory", k, fdg_fs_list(argv[1]), -1, mem); } // 4 names, the text
    allocs = -1;
    // 4 names and two dots, then the end: 7 calls. The tree: 7, then 5 in a, 4 in b
    for (int k = 0; k < 7; k++) { reads = k; is("list, read", k, fdg_fs_list(argv[1]), -1, io); }
    reads = 7; is("list, read", 7, fdg_fs_list(argv[1]), 4, 0);
    if (strcmp(fdg_fs_text(), "1/2/3/a")) { printf("FAIL list: %s\n", fdg_fs_text()); bad = 1; }
    for (int k = 0; k < 15; k++) { reads = k; is("walk, read", k, walk(argv[1]), -1, io); }
    reads = -1;
    is("walk", 0, walk(argv[1]), 5, 0);
    return bad;
}
C
cc -O1 -g -w -fsanitize=address,undefined -DFS_C="\"$here/../std/fs.c\"" "$dir/test.c" -o "$dir/test" || { echo "FAIL cc"; exit 1; }
"$dir/test" "$dir/t" 2>&1 || exit 1
echo "fs errors: all passed"
