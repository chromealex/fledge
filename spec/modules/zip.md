# zip: gzip and zip archives

`use zip`. gzip comes from zlib, archives from libzip. Data is a `str`, which may hold any byte.

| Call | Result |
|---|---|
| `zip.compress(data)` | data as gzip, level 6: for `.gz` files and HTTP `Content-Encoding: gzip` |
| `zip.decompress(data)` | the data of gzip (also several members) or zlib data |
| `zip.list(path)` | `[zip.Entry]` of the archive, in its order; folders end in `/` |
| `zip.read(path, name)` | the data of one file of the archive |
| `zip.extract(path, dir)` | writes all files into dir, making folders; returns how many files |
| `zip.write(path, files)` | makes the archive (or replaces it) from `[zip.File]`, with deflate |

```
struct Entry { name: str, size: long, packed: long }   // size before and after compression
struct File { name: str, data: str }                    // name with / between folders
```

- `extract` refuses archives with absolute names or `..` parts before it writes anything.
- Until the language has results with errors (`T!`), a missing or damaged archive, or data that is not gzip,
  stops the program with a message that starts with `zip:`.

```
use zip

fn main() {
    let text = read_file("access.log")
    write_file("access.log.gz", zip.compress(text))
    assert zip.decompress(read_file("access.log.gz")) == text

    zip.write("site.zip", [zip.File { name: "index.html", data: "<h1>hi</h1>" },
                           zip.File { name: "css/main.css", data: "h1 { color: red }" }])
    for e in zip.list("site.zip") {
        print(e.name + " " + str(e.size))
    }
    print(zip.read("site.zip", "css/main.css"))
    print(zip.extract("site.zip", "out"))   // 2
}
```

Needs zlib and libzip: macOS `brew install libzip` (zlib is part of macOS), Linux `apt install zlib1g-dev libzip-dev`.
