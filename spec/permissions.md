# Capabilities: what a program may do

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

A program says what it may do outside itself with `allow` lines at the top of its main file, next to the `use` lines:

```
use http
use fs
allow net:api.example.com, read:./data, write:./out

fn main() {
	let r = http.get("https://api.example.com/items")?
	write_file("out/items.json", r.body)
}
```

A program without `allow` lines may do everything, as before. A program with them may do only what they name.

## Capabilities

| Name | Gives |
|---|---|
| `fs`, `fs:PATH` | read and write files and folders; with a path only below it |
| `read`, `read:PATH` | read files, list folders, file details, `file_exists` |
| `write`, `write:PATH` | create, change, rename and remove files and folders |
| `net`, `net:HOST`, `net:HOST:PORT` | connect to any host, or only to these; `net:*.example.com` for subdomains |
| `net:*:PORT`, `net:*` | serve on that port (http, websocket), or on any port and connect anywhere |
| `process` | run other programs (`process.run`, `pipe`, `shell`); they are not limited, so it is as much as everything |
| `env`, `env:NAME`, `env:PREFIX_*` | read and set environment variables |
| `ffi` | `extern fn`, `link`, `use c`, `use com`, `use objc`, `use vk`, `use gl`, `use js`, `use webgl` and `use webgpu` in the program's own files; C code is not limited, so it is as much as everything |
| `llm` | the llm module may reach its provider (any base_url), without `net` |
| `device` | open a window, play and record sound |

Several are separated by commas; a value with a comma or a space goes in quotes: `read:"my data"`.
Paths count from the working folder when the program starts. Printing, arguments, standard input, `exit`, the
clock, random numbers, threads and the terminal need nothing.

## Checks

- Compile time: a call of a standard function, a built-in such as `read_file`, or an `extern fn` that needs a
  capability the program does not allow is FDG0018. Its fix adds the name to the `allow` line (or writes one).
  `fledge fix --allow none FILE` writes the `allow` line that a program without one needs.
- Run time: paths, hosts, ports and variable names outside what is allowed stop the program with FDG1027, also
  in a test. Paths are resolved first, with links and `..` followed, so `data/../secret` and a link in `data`
  that leads elsewhere are outside `read:./data`. Removing or renaming a link checks the link, not where it leads.
  A redirect of `http` goes only to allowed hosts; with limits, `http` speaks only http and https.
- `snap` reads its own snapshot file without `read`, and needs `write` when it writes one: `write:./__snapshots__`.
- `sqlite.open(":memory:")` needs nothing; a database file needs read and write. `postgres` checks the hosts of
  the connection, `PGHOST` or `localhost` when it names none.

## Packages

A package declares the same names in `capabilities` of its fledge.toml, and its code does not compile if it uses
another (FDG0028), also when the program has no `allow` line: `fledge spec packages`.

## Granting more

`fledge run --allow LIST FILE`, also for `check`, `fix`, `test` and `build`, grants more on top of the `allow`
lines: `--allow net,read:./data`. `--allow all` lifts every limit; `--allow none` adds nothing but makes a program
without `allow` lines limited too. A built program keeps what it was built with.

Embedded programs (spec/embedding.md) may do nothing until the host calls `fledge_allow(NULL, "read:./data", &err)`;
their own `allow` lines grant nothing there. `read_input`, `args`, the terminal, `jobs` and sleeping need `process` there.

## Limits

The checks guard what Fledge code does through the language and its standard modules. They do not limit C code
(`ffi`) or other programs (`process`). A path is checked, then opened: on every system, a link changed in between
by another program is not seen. On Windows paths are resolved the same way, with junctions, short names and
`\\?\` names; names compare without case. With limits, names that mean something else there are refused: `a:b`,
`C:x`, devices such as `NUL`, and names that end in a dot or a space.
