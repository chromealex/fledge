# config: settings from TOML and .env files

`use config`. Reads a settings file straight into your struct.

| Call | Result |
|---|---|
| `config.read(T, path)` | a `T` from `path`: TOML for `*.toml`; for `.env`, `.env.local`, `prod.env` the variables, names in lower case |
| `config.parse_toml(text)` | the TOML text as a `json.Value` object |
| `config.parse_env(text)` | the variables of a .env text, as `{str: str}` in their order |

`read` maps the file to `T` as `json.read` does (see `fledge spec json`): tables are structs or maps, arrays are arrays,
keys the struct does not have are skipped, a missing field is an error. Numbers and bools may also be given as text,
as all values of a .env file are: `PORT=8080` fills `port: int`; `true`, `yes`, `1` and their opposites fill a bool.

TOML: comments, `key = value`, dotted and quoted keys, `[table]`, `[a.b]`, `[[array of tables]]`; strings in `"…"` with escapes,
`'…'` as written, both also over several lines in `"""…"""` and `'''…'''`; integers with `_`, `0x`, `0o`, `0b`; floats, `inf`, `nan`;
`true`, `false`; arrays over several lines; inline tables `{ x = 1 }`. Dates and times stay text. Numbers are floats,
exact up to 2^53.

.env: one `NAME=value` per line; `export` before it is allowed; `#` starts a comment at the start of a line or after a space;
`"…"` takes the escapes `\n \t \r \\ \"` and may span lines; `'…'` is taken as written.

Errors name the file: `config app.toml: toml: expected `=` after the key at line 4`. Until the language has
results with errors (`T!`), they stop the program with that message.

```
use config

struct Db {
    url: str
    pool: int
}

struct Settings {
    name: str
    debug: bool
    db: Db
}

struct Secrets {
    api_key: str
}

fn main() {
    let s = config.read(Settings, "app.toml")     // name = "shop"  debug = true  [db] url = "…" pool = 4
    let k = config.read(Secrets, ".env")           // API_KEY=abc
    print(s.name + " " + str(s.db.pool) + " " + k.api_key)
}
```
