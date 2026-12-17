// C side of the standard module `cli` (std/cli.fdg).
#include <stdint.h>
#include <string.h>
#include <unistd.h>

// Writes to stderr, which Fledge code cannot reach by itself.
void fdg_cli_eprint(const char *s) {
    size_t n = strlen(s);
    while (n > 0) {
        ssize_t k = write(2, s, n);
        if (k <= 0) return;
        s += k;
        n -= (size_t)k;
    }
}
