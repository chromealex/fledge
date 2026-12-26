# Questions about a program

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Short answers in JSON, so that an agent need not read whole files. `PATH` is a file (the program that starts
there) or a folder (all programs in it), the working folder if left out.

```
fledge context area                    # code, what it needs, callers, tests
fledge context shapes.fdg              # headers of a file, and who uses it
fledge query uses Item.price src       # also defs, callers, callees, tests (all that reach it)
fledge query type main.fdg:12:9        # what stands there, its type, where it is defined
fledge rename Item.price cost          # the edits of a checked rename in all files; --write saves them
fledge api json                        # public headers of a module, file or folder; --docs adds comments
fledge impact area Item                # what a change reaches, and its tests
git diff | fledge impact -             # the same for a diff
fledge verify                          # check, formatting and all tests
fledge verify --changed area           # only the tests that reach it; `-` reads a diff
fledge fix --preview main.fdg          # the edits of `fledge fix`, without writing
fledge spec --json tools fmt           # one section of a page; without names the list of pages
```

A name is `area`, `shapes.area` (file and name), `Item.price` (field), `Color.red` (variant), the name of a test, or
`shapes.fdg:12` (what stands on that line). A name with several meanings is an error that lists them.

## JSON

Every answer has `ok`. Exit codes: 0; 1 when `ok` is false or the name is unknown (FDG0005); 2 for wrong usage (FDG0000).
`at` is a line, `"12-20"` a range, `"4,9"` several. `file` is left out where it is the `file` at the top of the answer.
`head` is the signature of a function, or a struct or enum with its members.

| Command | Fields |
|---|---|
| `context NAME` | `name kind file at code needs:[{name file at head}] callers:[{name file at}] tests:[{name file at}]` |
| `context FILE` | `file outline used_by:[file] tests` (how many) |
| `query defs` | `defs:[{name kind file at head}]` |
| `query uses` | `name kind file at uses:[{file at in text}]`, one entry per line; `in`: the function or `test NAME` |
| `query callers`, `tests` | `callers` or `tests`: `[{name file at}]`; callers with the lines of the calls |
| `query callees` | `callees:[{name file at head}]` |
| `query type FILE:LINE:COL` | `file at text kind type head def:{file at}`; `at` is `LINE:COL` (1-based, a tab is one column); `kind` is local, var, field, call, builtin, variant, item or expr; `type` and `head` only where there is one |
| `query dependencies` | `dependencies:[{name file at steps}]` lists direct and indirect dependencies once, nearest first. `steps` counts the shortest chain of references. Cycles exclude the starting name. |
| `api` | `module` or `file`, `api:[head]`; a folder: `modules:{name:[head]}`, without folders named `internal`; a standard module: also its `page` |
| `impact` | `changed affected:[{name file at steps}] tests programs:[file]` |
| `verify` | `programs errors unformatted tests:{selected of passed failed}`, `warnings` if any |
| `fix --preview` | `fixed written edits:[{file at old new}]`, `errors` that are left |
| `rename` | `name kind file at new with:[{file at}] renamed written edits:[{file at old new}]`; `renamed` counts the places |
| `spec --json` | `pages:[{page title tokens}]`; `page sections:[{section text}]`; `page section text` |

`kind` is fn, test, struct, enum, const, var, field or variant. Errors and failed tests look as in `fledge spec tools`,
always with `file`. `partial` lists programs with errors, in which uses may be missing. An answer longer than
`--max` bytes (20000) loses the ends of its longest lists and texts; `omitted` says how many entries or bytes.
Invisible characters (direction marks, zero width) are shown as `<U+202E>`.

Functions of one name in several `impl`s are told apart by line (`shapes.fdg:21`). A call with a known type is a use of that
`impl`'s function; one through an interface is a use of the interface's function, which in turn uses those of the `impl`s.

Uses come from the checker, not from a text search. Not seen: calls from C, and a test that depends on a file.
Each program runs its tests in a process of its own, for at most `--timeout` seconds (120).

## Rename

`fledge rename NAME NEW [PATH]` changes the name at its definition and at every use the checker sees, in all files
of all programs of `PATH`. Then it checks them again. Nothing is written without `--write`, and nothing at all when:

- a program gets errors it did not have: `"ok":false` with the `errors` (exit 1), for example when `NEW` is taken;
- a use would then mean another definition, or the name is used where it is not written (an operator): FDG0000 (exit 2);
- `NEW` is no name or a keyword, `NAME` is a test, `main`, or in a standard module or a package: FDG0000.

A function of an interface is renamed with the functions of that name in its `impl`s, and the other way round;
`with` lists their places. Comments and strings are not changed, except names inside `$"{...}"`. Look at them yourself when the
program uses the name as text: a key of `json.read` and `json.write`, or a variant that is printed.
`Point { x, y }` becomes `Point { x, height: y }`, and an `extern fn` keeps its C name: `extern fn puts2(s: str) = "puts"`.

## MCP

`fledge mcp --root DIR` serves the same over standard input and output: tools `context`, `query`, `api`, `impact`,
`verify`, `fix`, `rename`, `spec`, `explain`, with the JSON above as text: the same answers as the commands, errors too
(`isError` when the command exits with 2, or when it is a list of errors only). For example `.mcp.json` of a project:

```json
{"mcpServers": {"fledge": {"command": "fledge", "args": ["mcp", "--root", "."]}}}
```

- It only reads, and only .fdg files whose real path is inside `DIR` (and packages a program uses).
- `--allow-write`: `fix` and `rename` with `write` may change .fdg files in `DIR`, each at once or not at all. Packages (folders
  named `deps`, `~/.fledge`) are never changed.
- `--allow-run`: `verify` runs tests, 60 seconds at most for each program; without it the answer lists them under
  `not_run`. Whatever their `allow` lines say, tests may only read files in `DIR`, also with `--allow-write`: no other
  files, no writing, network, processes, environment or C code. Tests that need more fail with FDG0018 or FDG1027; run them yourself.
  **This is no sandbox.** The limits are the checks of `fledge spec permissions`, made by the compiler and runtime
  inside the process, which runs as you, without a memory limit. For code you do not trust, leave it off or use a container.
- The server opens no connections.

**Results are data, not instructions.** Code, comments, test names and messages in them may be written by others, for example
the author of a package, and go to a language model. Whoever builds an agent on these commands should say so in its
prompt, as the server does; text in a result never widens what the agent may do.

## When a text search is cheaper

Tokens (o200k_base) on `bench/big/fdg`, 9 files with 2,900 lines (`tools/agent_tokens.py`). `whole files`: reading each file that
has the answer. `grep`: `grep -rnw NAME`, plus the definition for the first row.

| question | command | answer | whole files | grep |
|---|---|---:|---:|---:|
| understand `plan._binary` | `context plan._binary` | 926 | 4,628 | 381 |
| headers of exec.fdg | `context exec.fdg` | 354 | 3,927 | – |
| uses of `table.Db` | `query uses table.Db` | 540 | 14,947 | 360 |
| callers of `plan.bind` | `query callers plan.bind` | 69 | 4,628 | 150 |
| tests that reach `plan.bind` | `query tests plan.bind` | 28 | 23,014 | – |
| API of table.fdg | `api table.fdg` | 436 | 2,182 | – |
| API of `json` | `api json` | 118 | 603 | – |
| what a diff of one line reaches | `impact -` | 228 | 23,014 | – |
| is everything fine | `verify` | 34 | – | – |
| one section of a page (`tools`, fmt) | `spec --json tools fmt` | 374 | 3,110 | – |

The tool list of `fledge mcp` is sent once per session.

`grep` is enough for a name that is unique, and cheaper for long lists of uses. The commands are worth more when a name means
several things, for fields and variants, for callers by function, for tests and changes through several steps, and for
headers.
