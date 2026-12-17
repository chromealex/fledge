# csv

Tables as text, by RFC 4180: `use csv`. Fields are separated by commas, rows end with `\n` or `\r\n`.
A field in double quotes may hold commas, line breaks and `""` for a quote.

| Call | Result |
|---|---|
| `csv.parse(text)` | the rows, each a list of fields: `[[str]]!` |
| `csv.read(Row, text)` | one `Row` per line after the first, `[Row]!` |
| `csv.write(rows)` | text of `[[str]]`, or of `[Row]` with a first line of field names |
| `csv.open(path)` | a `csv.Reader!` that reads a file of any size row by row |
| `csv.next(r)` | the next row of the reader, `[str]?`; none at the end |

`csv.read` takes the field names from the first line, in any order; columns that `Row` does not have are skipped.
Fields of `Row` can be `str`, `int`, `long`, `float` and `bool` (`true`, `false`). A missing column, a row
with too few fields or a number that does not fit is an error that names the line and column.
`csv.write` quotes a field only when it needs it and ends every row with `\n`.

Errors: a quote that is not closed, or text after a closing quote, with the line.
An empty text has no rows. A line with nothing on it is a row with one empty field.

```
use csv

struct Sale {
    city: str
    amount: float
}

fn main() {
    let text = "city,amount,note\nOslo,12.5,\"cash, card\"\nRiga,3,\n"
    let sales = csv.read(Sale, text)!
    print(sales[0].city)                              // Oslo
    print(csv.write([["a", "b,c"], ["1", "say \"hi\""]]))
    let r = csv.open("big.csv")!
    var rows = 0
    while csv.next(r) {                               // see optional values in SPEC.md
        rows += 1
    }
    print(rows)
}
```
