# regex

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Patterns in text: `use regex`. Linear time, as in RE2 and Rust. Each pattern is compiled once.

| Call | Result |
|---|---|
| `regex.is_match(p, s)` | whether p matches somewhere in s; `^...$` for all of s |
| `regex.find(p, s)` | the first match, `regex.Match?` |
| `regex.find_all(p, s)` | all matches, not overlapping: `[regex.Match]` |
| `regex.replace(p, s, to)` | every match replaced; `$1`, `${name}` insert a group, `$$` a `$` |
| `regex.count(p, s)` | `long`: the number of matches of find_all, without making them |
| `regex.scan(p, s)`, `regex.next(sc)` | the matches of find_all one by one, `regex.Match?`, none after the last; or `for m in regex.scan(p, s) { }` |
| `regex.split(p, s)` | the parts between matches: `[str]` |
| `regex.group(m, name)` | text of a named group |
| `regex.escape(s)` | a pattern for s as it is |
| `regex.error(p)` | `""` if p is valid, else what is wrong |

`regex.Match` has `start`, `end` (bytes), `text`, `groups`: `groups[0]` is the whole
match, `groups[i]` group i. A group that took no part is `""`.

Syntax: `.` any character but `\n`, `[abc] [^a-z] [[:alpha:]] \d \w \s \D \W \S`; `* + ? {n} {n,} {n,m}`,
lazy with `?` after them; `a|b`; `(x)`, `(?:x)`, `(?P<name>x)`; `^ $` start and end, `\b \B` word edge;
`\n \t \x{263A}`, `\` before a sign. Write patterns as `@"\d{4}"`: a @-string keeps backslashes; `"${name}"` works as it stands. Flags: `(?i)` any case, `(?m)` `^ $` at lines, `(?s)` `.` takes
`\n`; `(?i:x)`. Classes take whole UTF-8 characters; `\d \w \s \b (?i)` know ASCII only.
No back-references, no look-around.

An invalid pattern stops the program; `fledge check` finds literal ones. Check others with `regex.error`. Fledge strings double the backslash: `"\\d+"`.

```
use regex

fn main() {
	let log = "GET /a 200\nGET /b 500"
	for m in regex.find_all("(?m)^GET (\\S+) (?P<code>\\d+)", log) {
		print(m.groups[1]+" "+regex.group(m, "code"))
	}
	print(regex.replace("(\\d+)", log, "<$1>"))
	print(join(regex.split(" +", "a  b c"), ","))  // a,b,c
}
```
