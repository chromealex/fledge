// 100,000 lookups of a row by its key; prints the sum of the ages found.
// pkg: sqlite3
#include <sqlite3.h>
#include <stdio.h>

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/users.db", argv[1]);
    sqlite3 *db;
    if (sqlite3_open(path, &db) != SQLITE_OK) return 1;
    sqlite3_stmt *st;
    sqlite3_prepare_v2(db, "select age from users where id = ?", -1, &st, 0);
    long ages = 0;
    for (long i = 0; i < 100000; i++) {
        sqlite3_bind_int64(st, 1, 1 + i * 7919 % 200000);
        if (sqlite3_step(st) == SQLITE_ROW) ages += sqlite3_column_int64(st, 0);
        sqlite3_reset(st);
    }
    sqlite3_finalize(st);
    sqlite3_close(db);
    printf("%ld\n", ages);
    return 0;
}
