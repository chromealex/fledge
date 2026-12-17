# cli: options and help for command-line programs

`use cli`. Declare the options, then parse the program's arguments; `--help` comes for free.

| Call | Result |
|---|---|
| `cli.options(program, about)` | a new `cli.Options` |
| `cli.flag(o, name, short, help)` | `--name` or `-s`: true when given; `short` is one letter or `""` |
| `cli.value(o, name, short, default, help)` | `--name V`, `--name=V`, `-s V` or `-sV`; `default` when not given |
| `cli.arg(o, name, help)` | the next word that is no option; required |
| `cli.rest(o, name, help)` | all words after those of `arg`, zero or more |
| `cli.parse(o)` | a `cli.Parsed` from `args()`; on `--help` or `-h` prints the help and exits with 0, on wrong arguments prints the error and the usage to stderr and exits with 2 |
| `cli.check_args(o, words, p)` | the same for `words`, without exiting: fills `p` and gives the error, or `""` |
| `cli.help(o)`, `cli.usage(o)` | the text of the help, and its first line |

```
struct Parsed {
    flags: {str: bool}    // every flag
    values: {str: str}    // every value and arg, as text
    rest: [str]           // the words of `rest`
    help: bool
}
```

Short flags combine: `-vq`. `--` ends the options. An unknown option gets a suggestion: `unknown option --cout; did you mean --count?`.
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
        if p.flags["verbose"] { print("== " + f) }
        let lines = split(read_file(f), "\n")
        for i in 0..min(int(p.values["count"]), len(lines)) { print(lines[i]) }
    }
}
```

`lines --help` lists the arguments and options with their help and defaults, in the order they were declared.
