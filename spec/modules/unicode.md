# unicode

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Characters of UTF-8 text: `use unicode`. Built-in `len`, `s[i]`, `slice`, `upper` and `lower` work on bytes
and ASCII; this module works on code points with the tables of Unicode 17.

| Call | Result |
|---|---|
| `unicode.len(s)` | number of code points: `unicode.len("été") == 3`, while `len("été") == 5` |
| `unicode.chars(s)` | `[str]`, one code point each |
| `unicode.codes(s)` | `[int]`, the code point numbers |
| `unicode.scan(s)` | the same one by one, for `for c in unicode.scan(s)`, without the array (spec/streams.md) |
| `unicode.count(s, f)` | how many code points `f` is true of: `unicode.count(s, unicode.is_letter)` |
| `unicode.char(code)` | str of one code point: `unicode.char(0x263A) == "☺"` |
| `unicode.upper(s)`, `unicode.lower(s)` | all letters in that case: `unicode.upper("straße") == "STRASSE"` |
| `unicode.width(s)` | columns in a terminal: 2 for wide CJK and emoji, 0 for combining marks |
| `unicode.nfc(s)` | the NFC normal form: `"e"` + U+0301 becomes `"é"` |
| `unicode.is_letter(code)`, `unicode.is_digit(code)`, `unicode.is_space(code)` | bool, for any script |

- Bytes that are not valid UTF-8 count as one U+FFFD each; `upper`, `lower` and `nfc` keep them.
  `encoding.is_utf8(s)` checks a text.
- Case changes do not depend on the language (no Turkish dotless i). `lower` turns a final `Σ` into `ς`.
- Compare text from different sources after `unicode.nfc`: the same letter may come in two forms.
- A code above 0x10FFFF or between 0xD800 and 0xDFFF in `unicode.char` stops the program (FDG1007).

```
use unicode

fn pad(s: str, cols: int) -> str {
	var out = s
	for i in unicode.width(s)..cols {
		out += " "
	}
	return out
}

test "count and case" {
	assert unicode.len("日本")==2&&unicode.width("日本")==4
	assert unicode.lower("ΟΔΟΣ")=="οδος"
	assert join(unicode.chars("añ"), "|")=="a|ñ"
}

fn main() {
	print(pad("名前", 10)+"|")
}
```
