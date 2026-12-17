// 20,000 lookups of a row by its key; prints the sum of the ages found.
// pkg: libpq
#include <libpq-fe.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    char path[4096], url[4096] = {0};
    snprintf(path, sizeof path, "%s/url.txt", argv[1]);
    FILE *f = fopen(path, "r");
    fgets(url, sizeof url, f);
    fclose(f);
    url[strcspn(url, "\n")] = 0;
    PGconn *c = PQconnectdb(url);
    if (PQstatus(c) != CONNECTION_OK) return 1;
    PQclear(PQprepare(c, "q", "select age from users where id = $1", 1, NULL));
    long ages = 0;
    for (long i = 0; i < 20000; i++) {
        char id[32];
        snprintf(id, sizeof id, "%ld", 1 + i * 7919 % 50000);
        const char *v[1] = {id};
        PGresult *r = PQexecPrepared(c, "q", 1, v, NULL, NULL, 0);
        ages += atol(PQgetvalue(r, 0, 0));
        PQclear(r);
    }
    PQfinish(c);
    printf("%ld\n", ages);
    return 0;
}
