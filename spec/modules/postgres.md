# postgres: a PostgreSQL server

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use postgres`. Through libpq, with the calls of `sqlite`. Every call that can fail returns `T!`.

| Call | Result |
|---|---|
| `postgres.open(url)` | `postgres.Db!`: a pool of up to 8 connections; url as libpq takes it |
| `postgres.open_pool(url, size)` | the same with up to `size` (1 to 1000), each made when first needed: for a busy server |
| `postgres.run(db, sql, values)` | `long!`: rows changed. Without values, sql may be a script of several statements |
| `postgres.rows(db, sql, values)` | `[[postgres.Value]]!`: each row's columns in the order of the SELECT |
| `postgres.rows_many(db, sql, lists)` | `[[[postgres.Value]]]!`: the rows of one statement for each list of values, all sent at once (one wait for the server instead of one a list; libpq 14 pipeline mode, else one by one) |
| `postgres.query(db, sql, values)`, `postgres.next(q)`, `postgres.err(q)`, `postgres.stop(q)` | rows one by one, as in sqlite: `for r in q { }`, then look at `postgres.err(q)` |
| `postgres.columns(db, sql)` | `[str]!`: the column names of a SELECT |
| `postgres.begin(db)`, `postgres.commit(db)`, `postgres.rollback(db)` | `!`: a transaction on one connection |
| `postgres.close(db)` | waits for active calls, closes all connections and frees the pool. Safe to repeat |
| `postgres.keep(db)` | a pool that a handler, task or part of `parallel` opens is closed when that work ends (also inside a transaction); keep leaves it open |
| `postgres.as_int(v)`, `postgres.as_float(v)`, `postgres.as_text(v)`, `postgres.is_null(v)` | as in sqlite |
| `postgres.version()` | libpq's version as int: 170012 |

```
enum Value { Null, Int(long), Float(f64), Text(str), Blob(str) }
```

- Parameters are `$1`, `$2`, ... Never build SQL with `+`.
- Columns of int types are `Int`, float4/float8 `Float`, bool `Int` 1 or 0, bytea `Blob`; everything else
  (numeric, dates, json, uuid) is `Text` as the server writes it. Give such values as `Text("2026-12-18")`.
- Threads may share one Db, for example an http handler that captured it: each call takes a free connection of
  the pool for itself and waits while all are in use. A `query` keeps its connection until its last row or
  `stop`. A Db cannot be an argument of `spawn`, go through a channel or be used in parallel code (`fledge spec concurrency`).
- **Transactions never mix.** From `begin` to `commit` or `rollback` the calls of the handler call or task that
  began use one connection; other work with the same Db uses others. A second `begin` inside is an error. A transaction that
  is still open when its handler call or task ends, also by a runtime error, is rolled back, and a query with rows left is ended.
  Work that waits for a connection while it holds one may wait for ever if all others do the same, so do not keep a
  `query` open around a `begin`.
- `commit` fails when the server kept nothing: also when a statement before it had failed (the server then rolls back),
  or without a `begin`. When the connection of a transaction is lost, each call fails until `rollback`; then begin again.
- `rows_many` runs one statement for each list: outside a transaction, when one fails, the others may be kept.
- Each SQL text is prepared once per connection, and again when a change of its tables gives it other columns (in a
  transaction, or for `query`, the first call after the change fails). Outside a transaction a broken connection is opened
  again on the next call.
- Text cannot hold a zero byte in PostgreSQL: such a `Text` is an error; give it as a `Blob` for a bytea column.
- There is no last_id: write `INSERT ... RETURNING id` and use `rows`.
- Errors carry the server's message and the SQL.

```
use postgres

fn main() {
	let db = postgres.open("postgres://app:secret@localhost:5432/shop")?
	postgres.run(db, "create table if not exists items(id serial primary key, name text, price float8)", [])?
	let ids = postgres.rows(db, "insert into items(name, price) values($1, $2) returning id",
		[postgres.Text("tea"), postgres.Float(1.5)])?
	print(postgres.as_int(ids[0][0]))
	for r in postgres.rows(db, "select name, price from items where price < $1", [postgres.Float(10.0)])? {
		print(postgres.as_text(r[0])+": "+str(postgres.as_float(r[1])))
	}
	postgres.close(db)
}
```

Needs libpq: macOS `brew install libpq`, Linux `apt install libpq-dev`.
