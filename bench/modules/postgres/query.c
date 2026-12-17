// Reads all 50,000 rows of a table four times; prints the sums of ages, of name lengths and of scores.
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
    PQclear(PQprepare(c, "q", "select id, name, age, score from users", 0, NULL));
    long ages = 0, names = 0;
    double score = 0;
    for (int k = 0; k < 4; k++) {
        PGresult *r = PQexecPrepared(c, "q", 0, NULL, NULL, NULL, 0);
        int n = PQntuples(r);
        for (int i = 0; i < n; i++) {
            names += PQgetlength(r, i, 1);
            ages += atol(PQgetvalue(r, i, 2));
            score += strtod(PQgetvalue(r, i, 3), NULL);
        }
        PQclear(r);
    }
    PQfinish(c);
    printf("%ld\n%ld\n%ld\n", ages, names, (long)score);
    return 0;
}
