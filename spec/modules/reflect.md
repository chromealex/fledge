# reflect: type ids, fields and a binary form of values

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use reflect`. For ECS pools, save files, replication and inspection tools. The
compiler makes everything per type, so a type that is never asked about costs nothing.

| Call | Result |
|---|---|
| `reflect.id(T)` | long: a hash of the name, fields and field types of T, also of the structs and enums inside; the same in every run, mode and machine; it changes when the layout changes |
| `reflect.name(T)` | str: `"Player"` |
| `reflect.fields(T)` | [str]: the fields of a struct, the variants of an enum, in order |
| `reflect.types(T)` | [str]: their types, as written: `"f64"`, `"[str]"`; for an enum the values of each variant, `"int, str"` |
| `reflect.encode(x)` | [u8]: x in binary |
| `reflect.decode(T, bytes)` | `T!`: the value back, or an error such as `reflect: the data ends at byte 12` |

`id`, `name`, `fields` and `types` are constants: they take a type, not a value. `encode` and `decode` work for
numbers, bool, str, arrays, maps, structs, enums (also with values) and `T?`; not for function values, `ptr` or
handles of threads.

The binary form: little-endian numbers in their size (int 4 bytes, long 8, f64 8, u8 1, bool 1); str and arrays
are a 4-byte count and the items; maps the count and the pairs; a struct its fields in order, without names; an
enum a 4-byte variant number and its values; `T?` a byte 0 or 1 and the value. Keep `reflect.id(T)` next to the
data to notice a changed layout.

`json.read` and `json.write` take enums with values too: `"Idle"` for a variant without values, `{"Busy": [3]}`
for one with values; and `T?` as `null` or the value.

```
use reflect

struct Pos {
	x: f64
	y: f64
}
enum Shape { Dot, Circle(f64), Box(Pos, Pos) }

fn main() {
	print(reflect.name(Pos) + " " + join(reflect.fields(Pos), ","))   // Pos x,y
	let b = reflect.encode(Circle(2.5))
	if let s = reflect.decode(Shape, b) {
		print(len(b))                                                   // 12
	}
	let key = reflect.id(Shape)                                        // stable across runs
}
```
