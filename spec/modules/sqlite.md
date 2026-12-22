# sqlite: a database in a file

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use sqlite`. SQLite through libsqlite3. Every call that can fail returns `T!` (see spec/errors.md).

| Call | Result |
|---|---|
| `sqlite.open(path)` | `sqlite.Db!`; makes the file if needed; `":memory:"` keeps it in memory |
| `sqlite.run(db, sql, values)` | `long!`: rows changed. Without values, sql may be a script of several statements |
| `sqlite.rows(db, sql, values)` | `[[sqlite.Value]]!`: each row's columns in the order of the SELECT |
| `sqlite.query(db, sql, values)` | `sqlite.Rows!`: a query whose rows come one by one, for results of any size |
| `sqlite.next(q)` | the next row, `[sqlite.Value]?`; none at the end or after an error; or loop: `for r in q { }` |
| `sqlite.err(q)` | why the rows ended too early, or "": for `sqlite.next`; a `for` over the rows fails at an error itself (spec/streams.md) |
| `sqlite.stop(q)` | ends a query before its last row |
| `sqlite.columns(db, sql)` | `[str]!`: the column names of a SELECT |
| `sqlite.begin(db)`, `sqlite.commit(db)`, `sqlite.rollback(db)` | `!`: a transaction |
| `sqlite.last_id(db)` | the rowid of the last INSERT of this task; 0 if none |
| `sqlite.close(db)` | closes it for all tasks; db cannot be used after this |
| `sqlite.keep(db)` | a db that a handler, task or part of `parallel` opens is closed when that work ends; keep leaves it open until `close` |
| `sqlite.as_int(v)`, `sqlite.as_float(v)`, `sqlite.as_text(v)`, `sqlite.is_null(v)` | a column value as long, f64, str; Null gives 0, 0.0, "" |
| `sqlite.version()` | the library version |

```
enum Value { Null, Int(long), Float(f64), Text(str), Blob(str) }
```

- `?` in sql takes the next item of values: `[sqlite.Text(name), sqlite.Int(age)]`. Never build SQL with `+`.
- An unused immutable local initialized directly by `sqlite.query(...)?` or `sqlite.query_now(...)?`
  releases the fresh statement immediately on success. Preparation errors still propagate. The query
  takes no steps. A reference anywhere in the function, including a capture, keeps the usual rule:
  read to the end or call `sqlite.stop(q)` when leaving early.
- Each SQL text is prepared once and kept with its db, so a loop of the same `run` is fast. Put many writes into
  one transaction: one `begin` and `commit` around 100,000 inserts instead of 100,000 commits.
- **One `Db` for all threads.** Tasks, handlers of `http`, `websocket` and `jobs` and parallel code may use the same
  `Db`: a copy of it is the same database. They use its one connection in turn, call by call, so `:memory:`, PRAGMAs and
  temporary tables are the same for all.
- **Transactions never mix.** From `begin` to `commit` or `rollback` the database belongs to the task, handler call or
  part of `parallel` that began; the others wait in turn; when one transaction stays open for 5 seconds, their calls fail with "is locked". Keep
  transactions short. One that is still open when its task or handler call ends, also by a runtime error, is rolled
  back. Parallel code inside a transaction cannot use the database: its parts wait for the end of the transaction.
- `last_id`, and `last_insert_rowid()` in SQL, are those of the task itself.
- For reads that run at the same time open one `Db` per task, for a file in WAL mode (`pragma journal_mode = wal`).
- Errors carry SQLite's message and the SQL: `sqlite: UNIQUE constraint failed: users.name in: insert ...`.
- Text with zero bytes in it should be stored as Blob.
- `rows` gives the whole result; a loop over `query` gives one row at a time, so a table of any size needs
  little memory: `for r in q { ... }`, which fails, as `?` does, if the rows end by an error.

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
