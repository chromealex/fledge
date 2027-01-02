# digests

Checks and codes of bytes in [Fledge](https://github.com/chromealex/fledge) alone. `crypto` and `encoding` of the
standard library do most of this for a `str`; this package works on `[u8]`, needs no library of C, and takes a
SHA-256 in pieces.

```fdg
use digests

fn main() {
	let data: [u8] = [97, 98, 99]
	print(str(digests.hex(digests.sha256(data), false))) // ba7816bf…
	print(digests.crc32(data))                           // 891568578
}
```

| | Result |
|---|---|
| `sha256(data)`, `hmac_sha256(key, message)` | 32 bytes (FIPS 180-4, RFC 2104) |
| `sha_start()`, `sha_add(state, kept, count, data)`, `sha_end(state, kept, count)` | the same in pieces: `kept` has room for 64 bytes, `count` is how many bytes came before |
| `crc32(data)`, `crc32_start(data, count)` | the check of PNG, zip and gzip, as an `int` with all 32 bits; the second one of the first `count` bytes |
| `adler32(data)` | the check of zlib |
| `base64(data, url, pad)`, `from_base64(text, strict, gaps, ok)` | RFC 4648, either alphabet; `ok[0]` is 1 if the text was right |
| `hex(data, upper)`, `from_hex(text, ok)` | two digits for each byte |
| `equal(a, b)` | compares in a time that does not tell where they differ |
| `png(rgba, width, height)` | a PNG file without compression |

`crypto.sha256` is faster for large data. Use `crypto` for passwords, keys and encryption.

Run `fledge test digests.fdg` to check the package. MIT license.
