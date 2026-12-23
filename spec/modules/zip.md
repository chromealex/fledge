# zip: gzip and zip archives

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use zip`. libdeflate (vendored, MIT) makes gzip and the module `inflate` reads it; archives come from libzip.
Data is a `str`, which may hold any byte. A program that calls `compress` contains libdeflate, so when you give it
to others, include libdeflate's MIT notice: part 1 of `THIRD-PARTY-NOTICES` (`fledge spec licenses`).
Every call can fail and returns `T!`; errors start with `zip:`.

| Call | Result |
|---|---|
| `zip.compress(data)` | `str!`: data as gzip, level 6: for `.gz` files and HTTP `Content-Encoding: gzip` |
| `zip.decompress(data)` | `str!`: the data of gzip (also several members) or zlib data |
| `zip.list(path)` | `[zip.Entry]!` of the archive, in its order; folders end in `/` |
| `zip.read(path, name)` | `str!`: the data of one file of the archive |
| `zip.read_all(path)` | `[zip.File]!`: every file with its data, without folders |
| `zip.extract(path, dir)` | `int!`: writes all files into dir, making folders; returns how many files |
| `zip.decompress_max(data, max)`, `zip.read_max(path, name, max)`, `zip.read_all_max(path, max)`, `zip.extract_max(path, dir, max)` | the same, but an error above max bytes (`long`) of data, all files together, names not counted: for data from strangers, where 10 KB can ask for 2 GB |
| `zip.write(path, files)` | `!`: makes the archive (or replaces it) from `[zip.File]`, with deflate |

```
struct Entry { name: str, size: long, packed: long }   // size before and after compression
struct File { name: str, data: str }                    // name with / between folders
```

- `extract` refuses archives with absolute names, `..` parts or names that go through a link inside the folder, before it writes anything;
  on Windows also names that no file has there: with `<>"|?*`, a dot or space at the end of a part, devices (`nul`, `com1`).
- `extract_max` stops at the file that goes over max; files written before it stay, and the error says how many.
- Damaged data is an error: checksums are always checked. So is a file over 2147483647 bytes, more than a `str` holds.

```
use zip

fn main() {
	let text = read_file("access.log")
	write_file("access.log.gz", zip.compress(text)?)
	assert zip.decompress(read_file("access.log.gz"))?==text

	zip.write("site.zip", [zip.File { name: "index.html", data: "<h1>hi</h1>" },
		zip.File { name: "css/main.css", data: "h1 { color: red }" }])?
	for e in zip.list("site.zip")? {
		print(e.name+" "+str(e.size))
	}
	print(zip.read("site.zip", "css/main.css")?)
	print(zip.extract("site.zip", "out")?)   // 2
}
```

Needs zlib and libzip: macOS `brew install libzip` (zlib is part of macOS), Linux `apt install zlib1g-dev libzip-dev`,
Windows `pacman -S mingw-w64-x86_64-libzip` in MSYS2, with its `mingw64\bin` on PATH.
