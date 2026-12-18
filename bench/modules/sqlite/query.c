// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
// pkg: sqlite3
#include <sqlite3.h>
#include <stdio.h>

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/users.db", argv[1]);
    sqlite3 *db;
    if (sqlite3_open(path, &db) != SQLITE_OK) return 1;
    sqlite3_stmt *st;
    sqlite3_prepare_v2(db, "select id, name, age, score from users", -1, &st, 0);
    long ages = 0, names = 0;
    double score = 0;
    for (int k = 0; k < 5; k++) {
        while (sqlite3_step(st) == SQLITE_ROW) {
            names += sqlite3_column_bytes(st, 1);
            ages += sqlite3_column_int64(st, 2);
            score += sqlite3_column_double(st, 3);
        }
        sqlite3_reset(st);
    }
    sqlite3_finalize(st);
    sqlite3_close(db);
    printf("%ld\n%ld\n%ld\n", ages, names, (long)score);
    return 0;
}
