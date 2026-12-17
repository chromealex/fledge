// 20,000 inserts with parameters in one transaction; prints the count.
// pkg: libpq
#include <libpq-fe.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static PGconn *connect_to(const char *dir) {
    char path[4096], url[4096] = {0};
    snprintf(path, sizeof path, "%s/url.txt", dir);
    FILE *f = fopen(path, "r");
    fgets(url, sizeof url, f);
    fclose(f);
    url[strcspn(url, "\n")] = 0;
    PGconn *c = PQconnectdb(url);
    if (PQstatus(c) != CONNECTION_OK) { fprintf(stderr, "%s", PQerrorMessage(c)); exit(1); }
    return c;
}

int main(int argc, char **argv) {
    PGconn *c = connect_to(argv[1]);
    PQclear(PQexec(c, "set client_min_messages to warning"));
    PQclear(PQexec(c, "drop table if exists insert_c; create table insert_c(id serial primary key, name text, age int, score float8)"));
    PQclear(PQexec(c, "begin"));
    PQclear(PQprepare(c, "ins", "insert into insert_c(name, age, score) values($1, $2, $3)", 3, NULL));
    for (int i = 0; i < 20000; i++) {
        char name[32], age[16], score[32];
        snprintf(name, sizeof name, "user%d", i);
        snprintf(age, sizeof age, "%d", 18 + i % 72);
        snprintf(score, sizeof score, "%.17g", (double)(i % 10000) / 100.0);
        const char *v[3] = {name, age, score};
        PGresult *r = PQexecPrepared(c, "ins", 3, v, NULL, NULL, 0);
        if (PQresultStatus(r) != PGRES_COMMAND_OK) { fprintf(stderr, "%s", PQresultErrorMessage(r)); return 1; }
        PQclear(r);
    }
    PQclear(PQexec(c, "commit"));
    PGresult *r = PQexec(c, "select count(*) from insert_c");
    printf("%s\n", PQgetvalue(r, 0, 0));
    PQclear(r);
    PQfinish(c);
    return 0;
}
