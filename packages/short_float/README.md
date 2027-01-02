# short_float

An f32 as text with nine digits, in [Fledge](https://github.com/chromealex/fledge) alone: what `%.9g` of C writes, enough
to read the same f32 back. For files and messages that other programs compare or read.

```fdg
use short_float

fn main() {
	print(short_float.text(0.1))  // 0.100000001
	print(short_float.text(1e10)) // 1e+10
}
```

`text(x)` gives the same text on every system, as its digits come from whole numbers. Half goes to the even digit;
`inf`, `nan` and `-0` are written as in C.

Run `fledge test short_float.fdg` to check the package. MIT license.
