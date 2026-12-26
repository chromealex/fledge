# url

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Addresses of the web: parts, query strings and percent-encoding, by RFC 3986: `use url`.

| Call | Result |
|---|---|
| `url.parse(s)` | the parts as `url.Url!` |
| `url.build(u)` | the text of a `url.Url` |
| `url.resolve(base, ref)` | ref read relative to base, as a browser does with a link: `str!` |
| `url.encode(s)` | s with every byte but `A-Z a-z 0-9 - . _ ~` as `%XX` |
| `url.decode(s)` | s with `%XX` as bytes: `str!` |
| `url.parse_query(q)` | `"a=1&b=x+y"` as a map `{"a": "1", "b": "x y"}`, decoded: `{str: str}!` |
| `url.encode_query(m)` | a map as a query string, keys in the order of the map |

`url.Url` has `scheme`, `user`, `password`, `host`, `port`, `path`, `query` and `fragment`, all `str`
but `port`, an int that is 0 when the text has none. `scheme` and `host` are in lower case; an IPv6 host keeps
its `[ ]`. `query` and `fragment` come without `?` and `#`. `user`, `password`, `path`, `query` and `fragment` stay
percent-encoded: decode them, or a query with `url.parse_query`, when needed, and `url.encode` what goes into them;
`url.build` writes them as they are. In a query `+` is a space; a key given twice keeps
the last value.

`url.parse` fails on text without a scheme (`example.com/x`), a port that is not a number up to 65535,
spaces and control characters, `%` without two hex digits, a second `@` before the host, and `http`, `https`, `ws` or
`wss` without a host.

```
use url

fn main() {
	let u = url.parse("https://Example.com:8080/a%20b/c?q=fledge+lang&page=2#top")?
	print(u.host+" "+str(u.port)+" "+u.path)          // example.com 8080 /a%20b/c
	let q = url.parse_query(u.query)?
	print(q["q"])                                     // fledge lang
	print(url.resolve("https://example.com/a/b", "../c")?) // https://example.com/c
	print(url.encode("a b&c"))                        // a%20b%26c
	print("/search?"+url.encode_query({"q": "x y", "n": "10"}))
}
```
