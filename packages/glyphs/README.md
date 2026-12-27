# glyphs

Reads fonts for [Fledge](https://github.com/chromealex/fledge): TrueType and OpenType files (.ttf, .otf) and collections
(.ttc). It finds the glyph of a character, its width and kerning, its outline, and draws it with smooth edges. No
capabilities.

```fdg
use glyphs

fn main() {
	if let f = glyphs.open(read_file("Inter-Regular.ttf"), 0) {
		let scale = 24.0/f32(glyphs.em(f))
		let g = glyphs.find(f, 'g')
		print(f32(glyphs.advance(f, g)+glyphs.kern(f, g, glyphs.find(f, 'o')))*scale)
		let p = glyphs.draw(f, g, scale)
		for y in 0..p.height { print(join(map(p.pixels[y*p.width..(y+1)*p.width], x => x>127 ? "#" : "."), "")) }
	}
}
```

| Function | What |
|---|---|
| `glyphs.count(data)`, `glyphs.open(data, index)` | the fonts of a file |
| `glyphs.count_in(bytes)`, `glyphs.open_in(bytes, index)` | the same for a `[u8]`, which is read in place and not copied |
| `f.tables` | where the parts are in the file, numbers alone: `glyphs.Font { data: bytes, tables: t }` is the font again, for instance in an `@export` for C |
| `glyphs.find(f, code)` | the glyph of a character, 0 if there is none |
| `glyphs.advance`, `bearing`, `kern`, `box` | distances and sizes, in units of the font |
| `glyphs.em(f)`, `lines(f, old)`, `name(f, which)` | units per em, height of lines, names |
| `glyphs.outline_of(f, glyph)` | lines and curves, for instance to make a mesh |
| `glyphs.draw(f, glyph, scale)` | a picture with one byte a pixel |
| `raster.fill(steps, ...)` of `glyphs/raster` | draws any outline |

Broken files give empty glyphs and zeros, not a crash. Not there: hinting, variable fonts (they show their default),
coloured glyphs, ligatures and the shaping of Arabic or Indic text, kerning that changes more than an advance.

Run `fledge test glyphs.fdg`, and the same for the other files, to check the package. MIT license; see NOTICE.
