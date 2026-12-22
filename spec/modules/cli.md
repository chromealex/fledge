# cli: options and help for command-line programs

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use cli`. Declare the options, then parse the program's arguments; `--help` comes for free.

| Call | Result |
|---|---|
| `cli.options(program, about)` | a new `cli.Options` |
| `cli.flag(o, name, short, help)` | `--name` or `-s`: true when given; `short` is one letter or `""` |
| `cli.value(o, name, short, default, help)` | `--name V`, `--name=V`, `-s V` or `-sV`; `default` when not given |
| `cli.arg(o, name, help)` | the next word that is no option; required |
| `cli.rest(o, name, help)` | all words after those of `arg`, zero or more |
| `cli.parse(o)` | a `cli.Parsed` from `args()`; `--help` or `-h` prints the help and exits with 0; wrong arguments print the error and usage to stderr and exit with 2 |
| `cli.parse_args(o, words)` | `Parsed!` for `words`, without exiting: wrong words are the error; `--help` sets `help` |
| `cli.help(o)`, `cli.usage(o)` | the text of the help, and its first line |

```
struct Parsed {
	flags: {str: bool}    // every flag
	values: {str: str}    // every value and arg, as text
	rest: [str]           // the words of `rest`
	help: bool
}
```

Short flags combine: `-vq`. `--` ends the options. Unknown options get a suggestion: `did you mean --count?`.
Convert values yourself: `int(p.values["count"])`.

```
use cli

fn main() {
	let o = cli.options("lines", "prints the first lines of files")
	cli.flag(o, "verbose", "v", "print file names")
	cli.value(o, "count", "n", "10", "lines per file")
	cli.arg(o, "file", "the first file")
	cli.rest(o, "more", "more files")
	let p = cli.parse(o)
	let files = [p.values["file"]]
	for f in p.rest { push(files, f) }
	for f in files {
		if p.flags["verbose"] { print("== "+f) }
		let lines = split(read_file(f), "\n")
		for i in 0..min(int(p.values["count"]), len(lines)) { print(lines[i]) }
	}
}
```

`lines --help` lists the arguments and options with their help and defaults, in the order they were declared.
