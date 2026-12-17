# json: reading and writing JSON

`use json`. Reads straight into your structs, or into `json.Value` when the shape is not known.

| Call | Result |
|---|---|
| `json.read(T, text)` | a `T` from JSON text; T is a struct, array, map, number, str, bool, enum or `json.Value` |
| `json.parse(text)` | the `json.Value` of the text |
| `json.write(x)` | x as JSON in one line, without spaces; x of any type that `read` takes |
| `json.pretty(x)` | the same with two spaces of indent, one item per line |
| `json.get(v, key)` | the value under `key` of an object, else `Null` |
| `json.at(v, i)` | item `i` of an array, else `Null` |
| `json.quote(s)` | s as a JSON string, with quotes and escapes |

```
enum Value { Null, Bool(bool), Num(float), Str(str), Arr([Value]), Obj({str: Value}) }
```

How types map:

- A struct is an object with one key per field, in the order of the fields. Keys that the struct does not have are
  skipped; a missing field is an error. Fields whose names begin with `_` cannot be read or written.
- `[T]` is an array; `{str: T}` an object; `{int: T}` and `{long: T}` an object with keys like `"12"`.
- int, long, u64 and the small types must be whole numbers in their range; float takes any number.
- An enum without values is its variant's name: `"Red"`. Enums with values other than `json.Value` are not supported.
- Writing keeps the order of map keys and object keys. Whole floats are written without `.0`; NaN and infinity as `null`.

Errors name line and column: `json: missing field `age` of User at line 3, column 1`.
Until the language has results with errors (`T!`), a failed `read` or `parse` stops the program with that message.
Nesting deeper than 500 is an error.

```
use json

struct User {
    name: str
    age: int
    tags: [str]
}

fn main() {
    let users = json.read([User], read_file("users.json"))
    users[0].age += 1
    write_file("users.json", json.pretty(users))
    let v = json.parse("{\"a\": [1, 2]}")
    match json.at(json.get(v, "a"), 1) {
        json.Num(n) => print(n)
        _ => print("no number")
    }
}
```
