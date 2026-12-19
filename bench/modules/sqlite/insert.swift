// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
import Foundation
import SQLite3

let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
let path = CommandLine.arguments[1] + "/insert-swift.db"
try? FileManager.default.removeItem(atPath: path)
var db: OpaquePointer?
guard sqlite3_open(path, &db) == SQLITE_OK else { fatalError("open") }
sqlite3_exec(db, "create table users(id integer primary key, name text not null, age int not null, score real not null)", nil, nil, nil)
sqlite3_exec(db, "begin", nil, nil, nil)
var st: OpaquePointer?
sqlite3_prepare_v2(db, "insert into users(name, age, score) values(?, ?, ?)", -1, &st, nil)
for i in 0..<Int64(200000) {
    sqlite3_bind_text(st, 1, "user\(i)", -1, transient)
    sqlite3_bind_int64(st, 2, 18 + i % 72)
    sqlite3_bind_double(st, 3, Double(i % 10000) / 100.0)
    guard sqlite3_step(st) == SQLITE_DONE else { fatalError("insert") }
    sqlite3_reset(st)
}
sqlite3_finalize(st)
sqlite3_exec(db, "commit", nil, nil, nil)
sqlite3_prepare_v2(db, "select count(*) from users", -1, &st, nil)
sqlite3_step(st)
print(sqlite3_column_int64(st, 0))
sqlite3_finalize(st)
sqlite3_close(db)
