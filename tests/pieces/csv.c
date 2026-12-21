// Random files, good and broken ones, read in one piece and in random small ones: std/csv.c must give the same
// rows and the same error, with the line counted from the start of the file. Usage: csv FILE (a name to write to)
static unsigned long long cut_at;
#define CSV_PIECE (size_t)cut_at
#include "std_csv.c" // std/csv.c, which the script copies
void tn_cap_path(const char *path, int32_t how) { (void)path; (void)how; }
// the runtime's room for a text that C writes: here plain memory, valid until the next field
char *tn_module_room(int64_t n) { static char *b; free(b); b = malloc((size_t)n + 1); b[n] = 0; return b; }
#ifdef _WIN32
wchar_t *tn_wide(const char *s) { // the runtime's; the one path here is ASCII
    size_t n = strlen(s) + 1;
    wchar_t *w = malloc(n * sizeof *w);
    for (size_t i = 0; w && i < n; i++) w[i] = (wchar_t)s[i];
    return w;
}
#endif

static uint64_t seed = 88172645463325252ull;
static unsigned rnd(unsigned n) {
    seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
    return (unsigned)(seed >> 13) % n;
}
static char said[2][1 << 16];
// all rows, and the error with its line, as text
static void rows(const char *path, int cut, char *o) {
    char *end = o + (1 << 16);
    void *p = fdg_csv_file(path);
    if (!p) { printf("FAIL cannot open %s\n", path); exit(1); }
    for (;;) {
        cut_at = cut ? 1 + rnd(rnd(3) ? 3 : 40) : 1 << 20;
        int64_t k = fdg_csv_row(p);
        for (int64_t i = 0; i < k; i++) o += snprintf(o, (size_t)(end - o), "[%s]", fdg_csv_field(p, i));
        o += snprintf(o, (size_t)(end - o), "\n");
        if (k > 0) continue;
        snprintf(o, (size_t)(end - o), "%d line %d", (int)k, k < 0 ? (int)fdg_csv_where(p) : 0);
        break;
    }
    fdg_csv_close(p);
}

int main(int argc, char **argv) {
    static const char *const bits[] = { "\"", "\"\"", ",", "\n", "\r\n", "\r", "a", "bcd ", "\"e,\r\n\"", "\",\"", "\"\r\n\"", "\n\n\n" };
    long good = 0, refused = 0, bad = 0;
    if (argc < 2) return 2;
    for (int round = 0; round < 8000; round++) {
        FILE *f = fopen(argv[1], "wb");
        if (!f) { printf("FAIL cannot write %s\n", argv[1]); return 1; }
        int wild = rnd(2); // else whole fields, so that the error comes late or never
        for (unsigned n = rnd(40); n; n--) {
            if (wild) fputs(bits[rnd(sizeof bits / sizeof *bits)], f);
            else {
                fputs((const char *const[]){ "a", "", "\"b\"\"\r\nc\"", "\"\"", "\"\"\"\"", "\"d,\ne\"" }[rnd(6)], f);
                fputs((const char *const[]){ ",", "\n", "\r\n" }[rnd(3)], f);
            }
        }
        if (rnd(10) == 0) fputs("\"x\"y", f);
        fclose(f);
        rows(argv[1], 0, said[0]);
        rows(argv[1], 1, said[1]);
        strstr(said[0], "\n0 line") ? good++ : refused++;
        if (strcmp(said[0], said[1]) && bad++ < 3) printf("FAIL whole:\n%s\nin pieces:\n%s\n", said[0], said[1]);
    }
    if (good < 1500 || refused < 1500) { printf("FAIL the files test too little: %ld good, %ld refused\n", good, refused); bad++; }
    return bad != 0;
}
