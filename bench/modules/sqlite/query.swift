// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
import SQLite3

var db: OpaquePointer?
guard sqlite3_open(CommandLine.arguments[1] + "/users.db", &db) == SQLITE_OK else { fatalError("open") }
var ages: Int64 = 0, names = 0, score = 0.0
for _ in 0..<5 {
    var st: OpaquePointer?
    sqlite3_prepare_v2(db, "select id, name, age, score from users", -1, &st, nil)
    while sqlite3_step(st) == SQLITE_ROW {
        let name = String(cString: sqlite3_column_text(st, 1))
        names += name.utf8.count
        ages += sqlite3_column_int64(st, 2)
        score += sqlite3_column_double(st, 3)
    }
    sqlite3_finalize(st)
}
sqlite3_close(db)
print("\(ages)\n\(names)\n\(Int64(score))")
