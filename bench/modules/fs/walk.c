// Walks a tree of 20,000 files (nftw); prints their number and total size.
#define _XOPEN_SOURCE 700
#include <ftw.h>
#include <stdio.h>

static long long n, total;

static int visit(const char *path, const struct stat *st, int kind, struct FTW *f) {
    (void)path, (void)f;
    if (kind == FTW_F) {
        n++;
        total += st->st_size;
    }
    return 0;
}

int main(int argc, char **argv) {
    char root[4096];
    snprintf(root, sizeof root, "%s/tree", argv[1]);
    nftw(root, visit, 64, FTW_PHYS);
    printf("%lld %lld\n", n, total);
    return 0;
}
