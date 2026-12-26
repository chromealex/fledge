# bignum

Large numbers for [Fledge](https://github.com/chromealex/fledge): exact ones, and ones with 18 digits and a huge
exponent. Only integers inside, so every platform gives the same digits. No capabilities.

```fdg
use bignum/huge
use bignum/format

fn main() {
	if let price = huge.times(huge.of(25), huge.power(huge.parse("1.15")??huge.of(1), 200)??huge.of(1)) {
		print(format.text(price, format.of("en", Suffix)))   // 34.5T
		print(format.text(price, format.of("ru", Suffix)))   // 34,5 трлн
	}
}
```

| Module | What |
|---|---|
| `bignum` | `Big`: exact whole numbers from 0, up to 4104 digits |
| `bignum/huge` | `Huge`: signed, 18 digits, an exponent of up to 10^15; powers, roots, `log10` |
| `bignum/format` | text for people: `1.23M`, `1,23 Mio.`, `123万`, `1.23e6`, `1.23aa`, all digits |

A function gives `none` where the result would be too large, below 0 for a `Big`, or has no value.

Run `fledge test format.fdg` to check the package. MIT license.
