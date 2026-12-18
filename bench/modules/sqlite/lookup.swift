// 100,000 lookups of a row by its key; prints the sum of the ages found.
import SQLite3

var db: OpaquePointer?
guard sqlite3_open(CommandLine.arguments[1] + "/users.db", &db) == SQLITE_OK else { fatalError("open") }
var st: OpaquePointer?
sqlite3_prepare_v2(db, "select age from users where id = ?", -1, &st, nil)
var ages: Int64 = 0
for i in 0..<Int64(100000) {
    sqlite3_bind_int64(st, 1, 1 + i * 7919 % 200000)
    guard sqlite3_step(st) == SQLITE_ROW else { fatalError("lookup") }
    ages += sqlite3_column_int64(st, 0)
    sqlite3_reset(st)
}
sqlite3_finalize(st)
sqlite3_close(db)
print(ages)
