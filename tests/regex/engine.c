// Runs every case of cases.txt through the engine of std/regex.c and prints the cases whose matches differ.
// A line: pattern, text and the matches that Rust's regex crate finds (start-end of each group, | after each
// match), separated by tabs; \\, \n and \t are escaped. Usage: engine cases.txt
#include "../../std/regex.c"
#include <stdio.h>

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
            while (rx_next(re, (const uint8_t *)t, tn, &pos, &last, 1, caps) && k < sizeof got - 600) {
                for (int g = 0; g < re->ngroups && g < 128; g++) k += (size_t)snprintf(got + k, sizeof got - k, "%ld-%ld ", caps[2 * g], caps[2 * g + 1]);
                k += (size_t)snprintf(got + k, sizeof got - k, "|");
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
