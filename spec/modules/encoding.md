# encoding

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Bytes as text and numbers as bytes: `use encoding`. Bytes are kept in a `str`, which may hold any byte.

| Call | Result |
|---|---|
| `encoding.base64(data)` | standard base64 with `=` padding |
| `encoding.base64_url(data)` | URL-safe base64 (`-` and `_`), no padding |
| `encoding.from_base64(s)`, `encoding.from_base64_url(s)` | the bytes, `str!`; padding is optional, whitespace is not allowed: `encoding.from_base64(s) ?? ""` |
| `encoding.hex(data)` | two lower-case digits per byte |
| `encoding.from_hex(s)` | the bytes, `str!`; upper or lower case |
| `encoding.is_utf8(s)` | whether s is valid UTF-8 |
| `encoding.u32_le(n)` | 4 bytes of n, lowest first |
| `encoding.from_u32_le(data, at)` | the number in bytes at to at+3 |
| `encoding.put_le(buf, at, x, size)`, `put_be` | writes `size` (1 to 8) bytes of u64 x into the `[u8]` buf at at |
| `encoding.get_le(buf, at, size)`, `get_be` | the u64 of `size` bytes in the `[u8]` buf at at |
| `encoding.f64_bits(x)`, `encoding.f32_bits(x)` | the bits of a float as u64, for `put_le` |
| `encoding.f64_from_bits(b)`, `encoding.f32_from_bits(b)` | the float of those bits, from `get_le` |

Numbers come in these types; each has `_le` (little endian, lowest byte first) and `_be` (big endian) functions:

| Type | Bytes | Fledge type |
|---|---|---|
| `i16`, `u16`, `i32` | 2, 2, 4 | int |
| `u32`, `i64` | 4, 8 | long |
| `u64` | 8 | u64 |
| `f32`, `f64` | 4, 8 | f64 (`f32_le(f64(x))`) |

So `encoding.f64_be(x)`, `encoding.from_i16_le(data, at)`. A single byte is `data[at]` and `chr(n)`.
Many numbers: `put_le` into one `array(n, 0)` of type `[u8]`, then `str(buf)`; that makes no str per number.
Read them back from the buffer with `get_le`, without a str of it.

- The `from_` functions for text give an error with the position of the first bad character.
- `from_..._le(data, at)` past the end of data stops the program with FDG1001, like an index.
- A number out of the range of its type, as in `encoding.u16_le(70000)`, stops the program with FDG1008.

```
use encoding

fn header(width: int, height: int) -> str {
	return "IMG1"+encoding.u32_le(long(width))+encoding.u32_le(long(height))
}

test "round trip" {
	let h = header(640, 480)
	assert encoding.from_u32_le(h, 8)==480
	assert encoding.hex("hi")=="6869"
	assert encoding.base64("hi")=="aGk="
}
```
