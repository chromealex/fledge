# inflate: decompress gzip, zlib and deflate data

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use inflate`. Fledge's own decompressor: no library needed. Data is a `str`, which may hold any byte.
For `.gz` files and zip archives use `zip`; this module is for other formats, for a limit on the size, and for data that
comes in pieces. Errors start with `inflate:`.

| Call | Result |
|---|---|
| `inflate.all(data, format, limit)` | `str!`: everything at once |
| `inflate.open(format, limit)` | `inflate.Stream!`: a stream for data in pieces |
| `inflate.feed(s, data, last)` | gives the stream its next input; `last`: nothing follows |
| `inflate.next(s)` | `str!`: the next output, at most 64 KB; `""` when it needs another `feed`, or at the end |
| `inflate.close(s)` | frees the memory of the stream |

- `format`: `inflate.Deflate` (raw, RFC 1951), `inflate.Zlib` (RFC 1950), `inflate.Gzip` (RFC 1952) or `inflate.Auto`
  (gzip or zlib, whichever the data begins with).
- `limit`: more output than this many bytes is an error; 0 is no limit. Set one for data from strangers: 10 KB can
  hold 10 MB.
- gzip and zlib members after each other are joined. Other data after the end, a wrong checksum or size and data that
  ends too early are errors. A distance that reaches before the start of the data always is one (RFC 1951); some
  versions of zlib let it pass.
- A stream keeps about 180 KB, however long the data is. Call `next` until it gives `""` before the next `feed`. The
  checksum comes last: do not trust the output before the end.

```
use inflate

fn main() {
	let text = inflate.all(read_file("log.gz"), inflate.Gzip, 100_000_000)?
	print(len(text))

	let s = inflate.open(inflate.Auto, 0)?
	inflate.feed(s, read_file("log.gz"), true)
	var size = 0
	while true {
		let part = inflate.next(s)?
		if part=="" { break }
		size += len(part)
	}
	inflate.close(s)
	print(size)
}
```
