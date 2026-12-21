// Runs every case of cases.txt through the engine of std/regex.c and prints the cases whose matches differ.
// A line: pattern, text and the matches that Rust's regex crate finds (start-end of each group, | after each
// match), separated by tabs; \\, \n and \t are escaped. Usage: engine cases.txt
// Each valid case also goes through fdg_regex_replace with a short and a long `to`, against the text made from the matches.
#include "../../std/regex.c"
#include <stdio.h>

// the runtime's texts that C writes in place, here in plain memory
static char *room;
static int64_t roomn = -1;
char *tn_module_room(int64_t n) { free(room); room = malloc((size_t)n + 1); room[n] = 0; roomn = n; return room; }
void tn_module_room_end(char *p, int64_t k) { (void)p; roomn = k; room[k] = 0; }

// Whether fdg_regex_replace(p, t, to) gives t with the matches at[0..m) (2 each) replaced by to.
static int replace_ok(const char *p, const char *t, long tn, const long *at, int m, const char *to) {
    static char want[1 << 18];
    long k = 0, from = 0, n = (long)strlen(to);
    for (int i = 0; i < 2 * m; i += 2) {
        if (k + (at[i] - from) + n >= (long)sizeof want) return 1;
        memcpy(want + k, t + from, (size_t)(at[i] - from)); k += at[i] - from;
        memcpy(want + k, to, (size_t)n); k += n;
        from = at[i + 1];
    }
    if (k + tn - from >= (long)sizeof want) return 1;
    memcpy(want + k, t + from, (size_t)(tn - from)); k += tn - from;
    roomn = -1;
    const char *got = fdg_regex_replace(p, (int64_t)strlen(p), t, tn, to, n);
    if (fdg_regex_same()) return m == 0;
    return m > 0 && got == room && roomn == k && !memcmp(got, want, (size_t)k);
}

static void unescape(char *s) {
    char *o = s;
    for (; *s; s++) {
        if (*s == '\\' && s[1]) { s++; *o++ = *s == 'n' ? '\n' : *s == 't' ? '\t' : *s; }
        else *o++ = *s;
    }
    *o = 0;
}

int main(int argc, char **argv) {
    FILE *f = fopen(argc > 1 ? argv[1] : "cases.txt", "r");
    if (!f) return 2;
    static char line[1 << 16], got[1 << 16];
    int bad = 0, n = 0;
    while (fgets(line, sizeof line, f)) {
        char *p = line, *t = strchr(p, '\t'), *want;
        if (!t) continue;
        *t++ = 0;
        want = strchr(t, '\t');
        *want++ = 0;
        want[strcspn(want, "\n")] = 0;
        unescape(p);
        unescape(t);
        const char *err;
        rx_re *re = rx_get(p, strlen(p), &err);
        size_t k = 0;
        if (!re) k += (size_t)snprintf(got, sizeof got, "ERR");
        else {
            long pos = 0, last = -1, caps[256], tn = (long)strlen(t);
            static long at[1 << 14];
            int m = 0, all = 1;
            while (rx_next(re, (const uint8_t *)t, tn, &pos, &last, 1, caps) && k < sizeof got - 600) {
                if (m < (1 << 13)) { at[2 * m] = caps[0]; at[2 * m + 1] = caps[1]; m++; } else all = 0;
                for (int g = 0; g < re->ngroups && g < 128; g++) k += (size_t)snprintf(got + k, sizeof got - k, "%ld-%ld ", caps[2 * g], caps[2 * g + 1]);
                k += (size_t)snprintf(got + k, sizeof got - k, "|");
            }
            if (k >= sizeof got - 600) all = 0;
            if (all && (!replace_ok(p, t, tn, at, m, "#") || !replace_ok(p, t, tn, at, m, "") || !replace_ok(p, t, tn, at, m, "<a longer one>"))) {
                if (++bad <= 10) printf("pattern %s\ntext %s\nreplace differs\n", p, t);
            }
        }
        got[k] = 0;
        n++;
        if (strcmp(got, want)) {
            if (++bad <= 10) printf("pattern %s\ntext %s\nwant %s\ngot  %s\n", p, t, want, got);
        }
    }
    printf("%d cases, %d differ\n", n, bad);
    return bad != 0;
}
