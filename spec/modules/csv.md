# csv

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Tables as text, by RFC 4180: `use csv`. Fields are separated by commas, rows end with `\n` or `\r\n`.
A field in double quotes may hold commas, line breaks and `""` for a quote.

| Call | Result |
|---|---|
| `csv.parse(text)` | the rows, each a list of fields: `[[str]]!` |
| `csv.write(rows)` | text of `[[str]]` |
| `csv.line(fields)` | text of one row, with its `\n` |
| `csv.open(path)` | a `csv.Reader!` that reads a file of any size row by row |
| `csv.reader(text)` | a `csv.Reader` of a text |
| `csv.next(r)` | the next row of the reader, `[str]?`; none at the end or after an error; or loop: `for row in r { }` |
| `csv.err(r)` | why the rows ended too early, or "": for `csv.next`; a `for` over the rows fails at a bad row itself (spec/streams.md) |
| `csv.stop(r)` | ends the reading early and closes the file |

`csv.write` and `csv.line` quote a field only when it needs it and end every row with `\n`.
Reading rows into structs (`csv.read(Row, text)`) is not there yet.

Errors: a quote that is not closed, or text after a closing quote, with the line.
An empty text has no rows; empty lines are skipped.

```
use csv

fn main() {
	let text = "city,amount,note\nOslo,12.5,\"cash, card\"\nRiga,3,\n"
	let rows = csv.parse(text)?
	print(rows[1][2])                                 // cash, card
	print(csv.write([["a", "b,c"], ["1", "say \"hi\""]]))
	for row in csv.open("big.csv")? { print(row[0]) }    // stops at a bad row, with its line
}
```
