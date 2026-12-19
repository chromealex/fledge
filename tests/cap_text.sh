#!/bin/bash
# What the permission checks make of the text of Windows paths (tn_cap_win_text in src/runtime.c), on every system: a table,
# and every short text out of a few characters. The part that asks Windows itself is in tests/permissions_paths.sh.
# Usage: tests/cap_text.sh
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d) || exit 1; trap 'rm -rf "$dir"' EXIT
cc=; for c in cc gcc clang; do command -v $c > /dev/null && { cc=$c; break; }; done
[ -n "$cc" ] || { echo "SKIP cap_text: no C compiler"; exit 0; }
{
    printf '#include <stdio.h>\n#include <string.h>\n'
    sed -n '/cap-win-text: start/,/cap-win-text: end/p' "$here/../src/runtime.c"
    cat <<'END'
// path; what is read of it (0: refused); the folder and the name for remove and rename (0: the whole path is taken)
static const char *const t[][4] = {
    {"a", "a", ".", "a"}, {"a/b", "a\\b", "a\\", "b"}, {"a\\b", "a\\b", "a\\", "b"}, {"a/b\\c", "a\\b\\c", "a\\b\\", "c"},
    {"", ".", 0, 0}, {".", ".", 0, 0}, {"..", "..", 0, 0}, {"a/", "a\\", 0, 0}, {"a\\", "a\\", 0, 0}, {"a\\..", "a\\..", 0, 0},
    {"a/.", "a\\.", 0, 0}, {"a\\..\\b", "a\\..\\b", "a\\..\\", "b"}, {"data/x\\..\\..\\secret", "data\\x\\..\\..\\secret", "data\\x\\..\\..\\", "secret"},
    {".git", ".git", ".", ".git"}, {"a..b", "a..b", ".", "a..b"}, {"a b", "a b", ".", "a b"}, {" a", " a", ".", " a"}, {"a//b", "a\\\\b", "a\\\\", "b"},
    // drives
    {"C:\\a", "C:\\a", "C:\\", "a"}, {"c:/a/b", "c:\\a\\b", "c:\\a\\", "b"}, {"C:\\", "C:\\", 0, 0}, {"C:/", "C:\\", 0, 0}, {"\\a", "\\a", "\\", "a"}, {"/", "\\", 0, 0},
    {"C:", 0, 0, 0}, {"C:x", 0, 0, 0}, {"C:..\\x", 0, 0, 0}, {"1:\\x", 0, 0, 0}, {"CC:\\x", 0, 0, 0}, {"a/C:/x", 0, 0, 0}, {":", 0, 0, 0},
    // shares
    {"\\\\h\\s\\a", "\\\\h\\s\\a", "\\\\h\\s\\", "a"}, {"//h/s/a/b", "\\\\h\\s\\a\\b", "\\\\h\\s\\a\\", "b"}, {"\\\\h\\s", "\\\\h\\s", 0, 0}, {"\\\\h\\s\\", "\\\\h\\s\\", 0, 0},
    {"\\\\h", 0, 0, 0}, {"\\\\h\\", 0, 0, 0}, {"\\\\", 0, 0, 0}, {"\\\\\\a\\b", 0, 0, 0}, {"\\\\..\\s\\a", 0, 0, 0}, {"\\\\h\\..\\a", 0, 0, 0}, {"\\\\h\\C:\\a", 0, 0, 0},
    // names with a prefix
    {"\\\\?\\C:\\a\\b", "C:\\a\\b", "C:\\a\\", "b"}, {"//?/C:/a", "C:\\a", "C:\\", "a"}, {"\\\\.\\C:\\a", "C:\\a", "C:\\", "a"}, {"\\??\\C:\\a", "C:\\a", "C:\\", "a"},
    {"\\\\?\\UNC\\h\\s\\a", "\\\\h\\s\\a", "\\\\h\\s\\", "a"}, {"\\\\?\\unc\\h\\s\\a", "\\\\h\\s\\a", "\\\\h\\s\\", "a"}, {"\\\\?\\C:\\a\\..\\b", 0, 0, 0}, {"\\\\?\\C:\\a.\\b", 0, 0, 0},
    {"\\\\?\\C:", 0, 0, 0}, {"\\\\?\\", 0, 0, 0}, {"\\\\?\\UNC\\", 0, 0, 0}, {"\\\\?\\a", 0, 0, 0}, {"\\\\.\\PhysicalDrive0", 0, 0, 0}, {"\\\\.\\pipe\\x", 0, 0, 0},
    {"\\\\?\\GLOBALROOT\\Device\\x", 0, 0, 0}, {"\\\\?\\Volume{1}\\x", 0, 0, 0}, {"\\\\.\\NUL", 0, 0, 0}, {"\\\\?", 0, 0, 0}, {"\\\\.\\\\C:\\a", 0, 0, 0},
    // streams, ends, characters
    {"a:b", 0, 0, 0}, {"d\\a:b", 0, 0, 0}, {"C:\\a:b", 0, 0, 0}, {"a::$DATA", 0, 0, 0}, {"a::$INDEX_ALLOCATION\\b", 0, 0, 0}, {"a:", 0, 0, 0},
    {"a.", 0, 0, 0}, {"a ", 0, 0, 0}, {"a. .", 0, 0, 0}, {"a./b", 0, 0, 0}, {"a \\b", 0, 0, 0}, {"...", 0, 0, 0}, {".. ", 0, 0, 0}, {". ", 0, 0, 0}, {" ", 0, 0, 0}, {"a\\.. \\b", 0, 0, 0},
    {"a*", 0, 0, 0}, {"a?b", 0, 0, 0}, {"a<b", 0, 0, 0}, {"a>b", 0, 0, 0}, {"a|b", 0, 0, 0}, {"a\"b", 0, 0, 0}, {"a\nb", 0, 0, 0}, {"a\x1f", 0, 0, 0},
    // devices
    {"NUL", 0, 0, 0}, {"nul", 0, 0, 0}, {"d/Nul", 0, 0, 0}, {"C:\\d\\NUL", 0, 0, 0}, {"NUL.txt", 0, 0, 0}, {"nul .txt", 0, 0, 0}, {"nul/a", 0, 0, 0}, {"CON", 0, 0, 0}, {"prn", 0, 0, 0}, {"aux.c", 0, 0, 0},
    {"COM1", 0, 0, 0}, {"com0", 0, 0, 0}, {"lpt9.x.y", 0, 0, 0}, {"COM\xc2\xb9", 0, 0, 0}, {"conin$", 0, 0, 0}, {"CONOUT$", 0, 0, 0}, {"NUL:", 0, 0, 0},
    {"NULL", "NULL", ".", "NULL"}, {"COM", "COM", ".", "COM"}, {"COM10", "COM10", ".", "COM10"}, {"com1x", "com1x", ".", "com1x"}, {"a.nul", "a.nul", ".", "a.nul"}, {"console", "console", ".", "console"},
    {"\xd0\xb4\xd0\xb0/\xc3\xa9", "\xd0\xb4\xd0\xb0\\\xc3\xa9", "\xd0\xb4\xd0\xb0\\", "\xc3\xa9"},
};
static int bad;
static void show(const char *p, int name, int ok, const char *d, const char *l) { bad++; printf("FAIL [%s] name=%d: %d [%s] [%s]\n", p, name, ok, d, l); }
// what holds for every path that is not refused
static void holds(const char *p) {
    char d[64], l[64];
    int whole = tn_cap_win_text(p, 0, d, l, sizeof d);
    if (whole && (*l || strchr(d, '/'))) show(p, 0, whole, d, l);
    if (whole) {
        const char *c = strchr(d, ':');
        if (c && (c != d + 1 || d[2] != '\\' || strchr(c + 1, ':'))) show(p, 0, whole, d, l);
        if (strchr(d, '?')) show(p, 0, whole, d, l);
    }
    int split = tn_cap_win_text(p, 2, d, l, sizeof d);
    if (split != whole) show(p, 2, split, d, l);
    size_t n = strlen(l);
    if (split && n && (strpbrk(l, "/\\:?") || l[n - 1] == '.' || l[n - 1] == ' ')) show(p, 2, split, d, l);
    // a path that ends in a name is never taken as one without
    size_t k = strlen(p);
    if (split && !n && k && p[k - 1] == 'a' && strncmp(d, "\\\\", 2)) show(p, 2, split, d, l);
}
int main(void) {
    char d[64], l[64];
    size_t n = sizeof t / sizeof *t;
    for (size_t i = 0; i < n; i++) {
        int ok = tn_cap_win_text(t[i][0], 0, d, l, sizeof d);
        if (ok != (t[i][1] != 0) || (ok && (strcmp(d, t[i][1]) || *l))) show(t[i][0], 0, ok, d, l);
        ok = tn_cap_win_text(t[i][0], 2, d, l, sizeof d);
        const char *wd = t[i][2] ? t[i][2] : t[i][1], *wl = t[i][3] ? t[i][3] : "";
        if (ok != (t[i][1] != 0) || (ok && (strcmp(d, wd) || strcmp(l, wl)))) show(t[i][0], 2, ok, d, l);
        holds(t[i][0]);
    }
    char longest[200];
    memset(longest, 'a', sizeof longest); longest[199] = 0;
    if (tn_cap_win_text(longest, 0, d, l, sizeof d)) show("too long", 0, 1, d, l);
    static const char set[] = "aC.: /\\?";
    char p[8];
    long all = 0;
    for (int len = 1; len <= 7; len++) {
        long m = 1;
        for (int i = 0; i < len; i++) m *= 8;
        for (long x = 0; x < m && bad < 20; x++, all++) {
            long y = x;
            for (int i = 0; i < len; i++, y /= 8) p[i] = set[y % 8];
            p[len] = 0;
            holds(p);
        }
    }
    printf("%zu paths of the table, %ld short ones\n", n, all);
    return bad != 0;
}
END
} > "$dir/t.c"
san=; [ "$(uname -s)" = Darwin ] && san="-fsanitize=address,undefined"
$cc -std=gnu11 -O1 -Wall -Wno-parentheses $san "$dir/t.c" -o "$dir/t" 2> "$dir/log" || { echo "FAIL cap_text does not compile: $(head -20 "$dir/log")"; exit 1; }
grep -q 'cap-win-text: start' "$dir/t.c" || { echo "FAIL the function is not in src/runtime.c"; exit 1; }
"$dir/t" || { echo "FAIL cap_text"; exit 1; }
echo "text of paths: all passed"
