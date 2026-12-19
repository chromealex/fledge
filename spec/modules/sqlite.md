# sqlite: a database in a file

`use sqlite`. SQLite through libsqlite3. Every call that can fail returns `T!` (see spec/errors.md).

| Call | Result |
|---|---|
| `sqlite.open(path)` | `sqlite.Db!`; makes the file if needed; `":memory:"` keeps it in memory |
| `sqlite.run(db, sql, values)` | `long!`: rows changed. Without values, sql may be a script of several statements |
| `sqlite.rows(db, sql, values)` | `[[sqlite.Value]]!`: each row's columns in the order of the SELECT |
| `sqlite.query(db, sql, values)` | `sqlite.Rows!`: a query whose rows come one by one, for results of any size |
| `sqlite.next(q)` | the next row, `[sqlite.Value]?`; none at the end or after an error (`q.err`) |
| `sqlite.stop(q)` | ends a query before its last row |
| `sqlite.columns(db, sql)` | `[str]!`: the column names of a SELECT |
| `sqlite.begin(db)`, `sqlite.commit(db)`, `sqlite.rollback(db)` | `!`: a transaction |
| `sqlite.last_id(db)` | the rowid of the last INSERT |
| `sqlite.close(db)` | db cannot be used after this |
| `sqlite.as_int(v)`, `sqlite.as_float(v)`, `sqlite.as_text(v)`, `sqlite.is_null(v)` | a column value as long, f64, str; Null gives 0, 0.0, "" |
| `sqlite.version()` | the library version |

```
enum Value { Null, Int(long), Float(f64), Text(str), Blob(str) }
```

- `?` in sql takes the next item of values: `[sqlite.Text(name), sqlite.Int(age)]`. Never build SQL with `+`.
- Each SQL text is prepared once and kept with its db, so a loop of the same `run` is fast. Put many writes into
  one transaction: one `begin` and `commit` around 100,000 inserts instead of 100,000 commits.
- Errors carry SQLite's message and the SQL: `sqlite: UNIQUE constraint failed: users.name in: insert ...`.
- Text with zero bytes in it should be stored as Blob.
- `rows` gives the whole result; `query` and `next` give one row at a time: loop with
  `while true { if let r = sqlite.next(q) { ... } else { break } }`. For now such a loop frees its rows only when
  it ends, so a big result still needs memory for all of them.

```
use sqlite

fn main() {
	let db = sqlite.open("shop.db")?
	sqlite.run(db, "create table if not exists items(id integer primary key, name text, price real)", [])?
	sqlite.begin(db)?
	sqlite.run(db, "insert into items(name, price) values(?, ?)", [sqlite.Text("tea"), sqlite.Float(1.5)])?
	sqlite.commit(db)?
	for r in sqlite.rows(db, "select name, price from items where price < ?", [sqlite.Float(10.0)])? {
		print(sqlite.as_text(r[0])+": "+str(sqlite.as_float(r[1])))
	}
	sqlite.close(db)
}
```

Needs libsqlite3: part of macOS (or `brew install sqlite`), Linux `apt install libsqlite3-dev`.
