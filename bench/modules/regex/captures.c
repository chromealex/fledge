// pkg-config: libpcre2-8
#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>
#include <stdio.h>
#include <stdlib.h>

static char *read_log(const char *dir, size_t *n) {
    char path[4096];
    snprintf(path, sizeof path, "%s/log.txt", dir);
    FILE *f = fopen(path, "rb");
    fseek(f, 0, SEEK_END);
    *n = (size_t)ftell(f);
    fseek(f, 0, SEEK_SET);
    char *s = malloc(*n);
    fread(s, 1, *n, f);
    fclose(f);
    return s;
}

int main(int argc, char **argv) {
    size_t n;
    char *text = read_log(argv[1], &n);
    int err;
    PCRE2_SIZE at;
    pcre2_code *re = pcre2_compile((PCRE2_SPTR) "status=5\\d\\d took=(\\d+)ms", PCRE2_ZERO_TERMINATED, 0, &err, &at, NULL);
    pcre2_jit_compile(re, PCRE2_JIT_COMPLETE);
    pcre2_match_data *md = pcre2_match_data_create_from_pattern(re, NULL);
    long count = 0, total = 0;
    PCRE2_SIZE pos = 0;
    while (pcre2_match(re, (PCRE2_SPTR)text, n, pos, 0, md, NULL) > 0) {
        PCRE2_SIZE *ov = pcre2_get_ovector_pointer(md);
        count++;
        total += strtol(text + ov[2], NULL, 10);
        pos = ov[1];
    }
    printf("%ld %ld\n", count, total);
    return 0;
}
