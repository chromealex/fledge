# json: reading and writing JSON

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use json`. Reads straight into your structs, or into `json.Value` when the shape is not known.

| Call | Result |
|---|---|
| `json.read(T, text)` | `T!`: a `T` from JSON text; T is a struct (also `Box[int]`), array, map, number, str, bool, enum or `json.Value`; a `T?` only inside of these |
| `json.parse(text)` | `Value!`: the value of the text |
| `json.write(x)` | x as JSON in one line, without spaces; x of any type that `read` takes, or a `T?` |
| `json.pretty(x)` | the same with two spaces of indent, one item per line |
| `json.get(v, key)` | the value under `key` of an object, else `Null` |
| `v[key]` | `json.get(v, key)`: `Null` for a missing key and for a value that is no object |
| `json.at(v, i)` | item `i` of an array, else `Null` |
| `json.items(v)` | the items of an array, else `[]` |
| `json.number_of(v)`, `json.str_of(v)` | the number or text of `v`, else `0.0` or `""` |
| `json.quote(s)` | s as a JSON string, with quotes and escapes |

```
enum Value { Null, Bool(bool), Num(f64), Str(str), Arr([Value]), Obj({str: Value}) }
```

How types map:

- A struct is an object with one key per field, in the order of the fields. Keys that the struct does not have are
  skipped; a missing field is an error. Fields whose names begin with `_` cannot be read or written.
- `[T]` is an array; `{str: T}` an object; `{int: T}` and `{long: T}` an object with keys like `"12"`.
- int, long, u64 and the small types must be whole numbers in their range; f64 takes any number.
- An enum without values is its variant's name: `"Red"`; a variant with values is `{"Circle": [2.5]}` (EXPERIMENTAL). `T?` is `null` or the value.
- Writing keeps the order of map keys and object keys. Whole floats are written without `.0`; NaN and infinity as `null`.

The error of `read` and `parse` names line and column: `json: missing field `age` of User at line 3, column 1`.
Nesting deeper than 500 is an error.

```
use json

struct User {
	name: str
	age: int
	tags: [str]
}

fn main() {
	let users = json.read([User], read_file("users.json"))?
	users[0].age += 1
	write_file("users.json", json.pretty(users))
	let v = json.parse("{\"a\": [1, 2]}")??json.Null
	match json.at(json.get(v, "a"), 1) {
		json.Num(n) => print(n)
		_ => print("no number")
	}
}
```
