# text_direction

Right-to-left text for games and tools, in [Fledge](https://github.com/chromealex/fledge) alone: Arabic letters take the
forms that join them, and a line is put into the order in which it is drawn from left to right. For programs that draw
glyph by glyph, without a library for the layout of text.

```fdg
use text_direction

fn main() {
	let line = text_direction.decode([0xD7, 0x90, 0xD7, 0x91, 0x20, 0x31, 0x32]) // the letters alef and bet, then 12
	let drawn = text_direction.visual(text_direction.shape(line), text_direction.AUTO)
	print(str(text_direction.encode(drawn)))                                    // 12, then bet and alef
}
```

Characters are numbers of Unicode, `[int]`; `decode` and `encode` change them from and to UTF-8.

| | Result |
|---|---|
| `shape(text)` | Arabic and Persian letters in their joined forms, lam and alef as one sign |
| `visual(text, direction)` | one line in the order of drawing, brackets turned; `AUTO`, `LTR` or `RTL` |
| `drawn(bytes, direction)` | both, from UTF-8 to UTF-8 |
| `first_strong(text)` | the direction of the first letter that has one |
| `is_rtl(c)`, `has_rtl(bytes)` | whether a character, or any of a text, goes from right to left |
| `is_rtl_language(tag)` | the same for a language such as `he` or `ar-EG` |

It follows the rules of UAX #9 that lines of an interface need, for two levels: numbers and Latin words in
right-to-left text and the other way round. It leaves out the marks that embed or isolate a direction. Break a text into
lines before `visual`. Letters that Unicode has no joined forms for stay as they are, and the font needs the presentation
forms (U+FB50 to U+FEFF).

Run `fledge test text_direction.fdg` to check the package. MIT license.
