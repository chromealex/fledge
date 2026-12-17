// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
// pkg: sqlite3
#include <sqlite3.h>
#include <stdio.h>

int main(int argc, char **argv) {
    char path[4096];
    snprintf(path, sizeof path, "%s/insert-c.db", argv[1]);
    remove(path);
    sqlite3 *db;
    if (sqlite3_open(path, &db) != SQLITE_OK) return 1;
    sqlite3_exec(db, "create table users(id integer primary key, name text not null, age int not null, score real not null)", 0, 0, 0);
    sqlite3_exec(db, "begin", 0, 0, 0);
    sqlite3_stmt *st;
    sqlite3_prepare_v2(db, "insert into users(name, age, score) values(?, ?, ?)", -1, &st, 0);
    for (long i = 0; i < 200000; i++) {
        char name[32];
        int n = snprintf(name, sizeof name, "user%ld", i);
        sqlite3_bind_text(st, 1, name, n, SQLITE_TRANSIENT);
        sqlite3_bind_int64(st, 2, 18 + i % 72);
        sqlite3_bind_double(st, 3, (double)(i % 10000) / 100.0);
        if (sqlite3_step(st) != SQLITE_DONE) return 1;
        sqlite3_reset(st);
    }
    sqlite3_finalize(st);
    sqlite3_exec(db, "commit", 0, 0, 0);
    sqlite3_prepare_v2(db, "select count(*) from users", -1, &st, 0);
    sqlite3_step(st);
    printf("%lld\n", sqlite3_column_int64(st, 0));
    sqlite3_finalize(st);
    sqlite3_close(db);
    return 0;
}
