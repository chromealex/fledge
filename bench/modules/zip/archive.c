// Packs the first 8 MB of a log as 2,000 files of 4 KB into a zip archive, then reads all files back. libzip.
// pkg: libzip
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <zip.h>

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/log.txt", argv[1]);
    FILE *f = fopen(path, "rb");
    char *text = malloc(2000 * 4096);
    fread(text, 1, 2000 * 4096, f);
    fclose(f);
    snprintf(path, sizeof path, "%s/c.zip", argv[1]);
    int err;
    zip_t *z = zip_open(path, ZIP_CREATE | ZIP_TRUNCATE, &err);
    for (int i = 0; i < 2000; i++) {
        char name[64];
        snprintf(name, sizeof name, "logs/part%d.txt", i);
        zip_source_t *s = zip_source_buffer(z, text + i * 4096, 4096, 0);
        zip_file_add(z, name, s, ZIP_FL_ENC_UTF_8);
    }
    if (zip_close(z) != 0) return 1;
    z = zip_open(path, ZIP_RDONLY, &err);
    long total = 0;
    zip_int64_t n = zip_get_num_entries(z, 0);
    for (zip_int64_t i = 0; i < n; i++) {
        zip_stat_t st;
        zip_stat_index(z, i, 0, &st);
        char *data = malloc(st.size);
        zip_file_t *zf = zip_fopen_index(z, i, 0);
        total += zip_fread(zf, data, st.size);
        zip_fclose(zf);
        free(data);
    }
    zip_discard(z);
    printf("2000\n%ld\n", total);
    return 0;
}
