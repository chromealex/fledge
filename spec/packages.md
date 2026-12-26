# Packages

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Find a package in the [public index](https://chromealex.github.io/fledge-index/) or with `fledge search slug`.
Run `fledge add slug` in the project directory. Put `use slug` at the top of your file.
In `main`, `print(slug.make("Fledge 1.0!"))` prints `fledge-1-0`.
See [the package example](https://github.com/chromealex/fledge-slug/tree/v0.1.0#readme) for a complete program.

Commit both `fledge.toml` and `fledge.lock`.
For a build without the network, run `fledge vendor` while online and take `deps/` with the project.
Then run `fledge fetch --locked --offline` before building.

Four standard modules also have independently versioned packages.
Install with `fledge add fledge_html` and write `use fledge_html as html` to keep calls such as
`html.escape(s)`. Plain `use html` still loads the built-in module unless a local file shadows it.
The other packages are `fledge_url`, `fledge_fixed` and `fledge_vector`.
Choose one source for a named type throughout an API. For example, the built-in `fixed.Q16`
and a package's `Q16` are distinct types. Only the documented functions are supported.
A leading underscore does not hide a helper.

You can also install [a sample package](https://github.com/chromealex/fledge-example-package) directly with
`fledge add https://github.com/chromealex/fledge-example-package.git@v0.1.0`.

A package is a git repository with a `fledge.toml` and a file named after the package at its top: `use geom` loads
`geom.fdg` of the package `geom`, `use geom/shapes` its `shapes.fdg`. Versions are git tags `v1.2.3` (or `1.2.3`).
An index is a folder of JSON files, one per package, read from a git repository, from raw HTTPS files, or from a
registry server; all three give the same JSON.

## Commands

```
fledge add https://github.com/ann/geom.git        # newest version tag; makes fledge.toml if there is none
fledge add https://github.com/ann/geom.git@v1.2.0 # that version; @TAG or @COMMIT pins exactly
fledge add geom                                   # from the index; geom@1.2.0 for a version
fledge add URL --as shapes                        # another name in `use`
fledge add https://github.com/chromealex/fledge --path packages/grid  # a package in a folder of a repository
fledge remove geom
fledge update [geom]                              # newest compatible versions, written to fledge.toml
fledge fetch [--locked] [--offline]               # get what fledge.lock names; check every hash
fledge vendor                                     # copy all packages into deps/ (commit it for offline builds)
fledge hash [DIR | URL@TAG]                       # content hash; for a tag also the index entry; --path DIR
fledge publish [--dry-run]                        # registry: upload; git index: print the entry for a PR
fledge yank geom@1.2.0 [--undo]                   # registry only; for a git index it is a PR
fledge search TEXT
```

All print one line of JSON, `{"ok":true,...}`, or `{"ok":false,"errors":[...]}` with exit code 1 and a code: FDG0025
(not found, not reachable, versions that do not fit), FDG0026 (contents differ) or FDG0027 (data refused, below).
`check`, `run`, `test` and `build` never touch the network: they read fledge.lock and the files in deps/ or the
cache. A dependency of fledge.toml that is not locked and fetched is error FDG0005 at its `use` line, which says to
run `fledge fetch`.

## fledge.toml

A small part of TOML: sections, `key = "text"`, and `key = { k = "v", ... }` on one line; `#` comments.

```toml
[package]
name = "app"              # lower-case letters, digits, _; starts with a letter; not a keyword or Windows device
version = "0.1.0"
capabilities = "net, fs"  # what its code may do outside itself; code that does more does not compile

[dependencies]
geom = "1.2.0"                                                  # index package, at least 1.2.0
vecs = { git = "https://github.com/ann/vecs.git", version = "1.0.0" }
draw = { git = "https://github.com/bo/draw.git", tag = "nightly" }  # or rev = "40-hex commit"
shapes = { package = "geom2", version = "2.0.0" }               # index package under another name
grid = { git = "https://github.com/chromealex/fledge", path = "packages/grid", rev = "40-hex commit" }

[registry]
index = "https://raw.githubusercontent.com/chromealex/fledge-index/main/"
```

`fledge add` refuses a name of a standard module (`json`, `http`, ...): give it another one with `--as`.
In the program its own files come first, then packages, then standard modules. In a package its own files come
first, then its dependencies, then standard modules; a package never sees the files of the program. A standard
module that a file names without a `use` line is used all the same (spec/short.md).

### Packages in folders of a repository

`path` names the folder of a package in its git repository; without it the package is the top of the repository.
The folder is the package: its fledge.toml, its capabilities and its content hash, with paths from the folder. It
is a path inside the repository, such as `packages/grid`: `..`, a leading `/`, a drive, `\` and `.git` are refused,
and in the commit it must be a folder, not a link or a file. `fledge add URL --path DIR` takes the newest version
tag that has the folder; when that tag has none it takes the commit of HEAD and says so.

In the fledge.toml of such a package, `noise = { path = "../noise" }` without `git` is the folder next to it in the
same repository, at the same commit. It may not lead out of the repository, and a project's own fledge.toml cannot
use it. Two folders of one repository at two commits that need the same third folder are an error that names both;
pin one commit in fledge.toml.

## Versions: minimal version selection

A version in fledge.toml is a minimum. Every requirement that any reachable version of any package names is
visited, and each package gets the highest minimum asked for (Go's minimal version selection). The result does not
depend on what was published later, so it needs no solver and is the same on every machine. 1.x versions are
compatible with each other, 0.y.z only within the same y; two incompatible minimums are an error that names both
packages that ask. A tag or commit pin in the project's fledge.toml wins over all other requirements; two
different pins deeper down are an error. `add` and `update` pick the newest version that is not yanked; a yanked
version still builds where a lock or a minimum names it, with a warning.

## fledge.lock

Written by add, remove, update and fetch; commit it. It is the same small TOML:

```toml
version = "1"

[root]
geom = { spec = "index:geom@1.2.0", id = "geom" }

[[package]]
id = "geom"
name = "geom"
version = "1.2.0"
source = "index+https://raw.githubusercontent.com/chromealex/fledge-index/main/"
tag = "v1.2.0"
rev = "9fceb02d0ae598e95dc970b74767f19372d61af8"
dl = "git+https://github.com/ann/geom.git"
hash = "sha256-5d1c..."
deps = { vecs = "vecs" }
```

A package from a folder of its repository has `path = "packages/grid"` after `source`. `[root]` records what fledge.toml asked; when fledge.toml changes, `fetch` resolves again (`--locked` fails
instead, for CI). `rev` is the full commit; `dl` says where the files are when that is not `source`: a git
repository or the download URL of a registry. `id` is the folder name under deps/ and is unique in the lock.

## Capabilities of a package

A package names in `capabilities` what its code does outside itself, with the names of `allow` (`fledge spec
permissions`): `read`, `write`, `fs` (both), `net`, `process`, `env`, `ffi`, `llm`, `device`. Names only, no values
such as `net:HOST`. Code of a package that uses something else is error FDG0028, in `check`, `run`, `test` and `build`
of every program that loads the file. The message has the package, the call and the line to write:

```text
package `geom` uses `read_file`, which needs `read`, but its fledge.toml does not declare that; its author adds: capabilities = "net, read"
```

- The package whose code has the call declares it, not the one that calls that package. If A calls B and B reads
  files, B declares `read`. `fledge add` and `update` print `new_capabilities` (`"geom: read"`) and `all_capabilities`
  (`"read: geom, vecs"`: what the whole tree may do and which package brings it); fledge.lock has them per package.
- A function counts where it is written, not where it is called. A closure of your program that reads a file and is
  handed to a package counts for your program. `let f = fs.list` in a package counts for the package.
- All code of a loaded file counts: functions that nothing calls, globals, and its `test` blocks; a generic function
  once it is used.
- `extern fn`, `link`, and the modules that reach C directly (`c`, `vk`, `com`, `objc`, `js`, ...) need `ffi`. C code can do everything, so read `ffi` (and `process`)
  as "everything".
- Your own program is not affected. `allow` lines still limit the program with all its packages (FDG0018).
- The capabilities in an index entry and in fledge.lock must be those of the package's fledge.toml, else FDG0027.
- `fledge publish` (also `--dry-run`) checks all files of the package first. `fledge fix` never changes a fetched package.

This checks what an author says against the Fledge code. It shows intent and changes of it: a text library that
starts to need `net` is visible in an update. It is no sandbox: a package that declares `ffi` or `process` can do all
that you can.

## Public and internal code

Every item and field of a file is public; a leading `_` means nothing. To keep code to a module or package, put its
file in a folder named `internal`:

```text
geom.fdg                    may use internal/core and shapes/round, not shapes/internal/area
internal/core.fdg           for every file of the package (or program), and for no other
shapes.fdg                  may use shapes/internal/area
shapes/round.fdg            may use shapes/internal/area
shapes/internal/area.fdg    for shapes.fdg and all files in shapes/, at any depth
```

- A `use` from elsewhere is error FDG0029, in every command, in tests and at a hot reload. With one `internal` inside
  another the innermost counts. Tests of internal code stand in its file or in a file beside it.
- Public functions may take and give values of internal types. The caller can keep such a value, read and set its
  fields, store it and pass it on, also to `json.write`, `snap` and the like; it cannot write the name of the type.
- Completion, messages and `fledge outline --all` leave out internal files that the main file cannot use.
- This is for order, not for safety: what a package may do is the matter of capabilities (`fledge spec permissions`).
- Promises of versions and of 1.0 cover the items that the documentation names, not all that can be reached.

## Content hash

`sha256-` and the SHA-256 of the lines `HEX  PATH\n`, one per file, sorted by path (bytes), where HEX is the
SHA-256 of the file. That is the output of `sha256sum` over the sorted files, so anyone can check it by hand. The
files are those of the git commit as stored (no line-end changes), without `.git` and a `deps/` folder at the top.
Packages may not hold symbolic links, submodules, or paths with `..`, `\` or a line break.

The hash is checked whenever files are fetched, on every `fetch` for the cache and for deps/, against fledge.lock
and against the index. A tag moved to other files, a changed mirror or a changed cache is an error
(FDG0026), never used.

## Cache and offline builds

`~/.fledge` (or `$FLEDGE_HOME`): `git/` bare mirrors of the repositories, `index/` copies of index files, `pkg/` the
files of each package by hash. Once fetched, everything works offline: `fledge fetch --offline` (or
`FLEDGE_OFFLINE=1`) uses only the cache. `fledge vendor` copies the packages to `deps/ID/`; the compiler takes deps/
before the cache, and fetch checks its hashes, so a project with deps/ committed builds with no network and no cache.
Several fledge processes may share the cache: each package lands in it whole, by renaming a finished folder. In one
project, `add`, `remove`, `update`, `fetch` and `vendor` take turns (a lock in `locks/`), so none loses the change of another.

A host that answers 429, 500, 502, 503 or 504 is asked again after 1, 2 and 4 s. If the index still cannot be reached,
fledge takes its copy of the last time and says so in a warning. `publish` and `yank` send their request once.

### Trying a new compiler offline

Keep the old compiler until the new one passes your tests. Copy the project with its manifest, lock and
`deps/` to a clean folder. Use an empty `FLEDGE_HOME`. Run `fledge fetch --locked --offline`, then build and
test. With a matching version 1 lock and complete vendored files, this checks the package hashes and
declared capabilities without changing the project's files. A missing or mismatched lock fails. Only run
`fetch` without `--locked` when you intend to allow changes to the lock.

The regression test uses a Git package and its transitive index dependency from an earlier compiler build.
It covers this source project with its original lock. Packages are experimental. Other lock versions,
older cache layouts and binary compatibility are outside this check.

## Indexes

The index is `FLEDGE_INDEX`, else `[registry] index` of fledge.toml, else the default
`https://raw.githubusercontent.com/chromealex/fledge-index/main/` (experimental). Forms: `https://...` and
`file://...` read single files (sparse: only the packages needed); `git+URL` reads a clone of the index repository.

Files of an index:

- `config.json`: `{"api": "https://host/api/v1", "search": "https://host/search.json"}`, both optional. `api` names
  a registry server, on the host of the index, that takes publish and yank; without it the index is changed by pull requests.
- `packages/NAME.json`, one per package:

```json
{"name": "geom", "description": "2D shapes", "repository": "https://github.com/ann/geom",
 "versions": [
  {"version": "1.2.0", "git": "https://github.com/ann/geom.git", "tag": "v1.2.0",
   "rev": "9fceb02d0ae598e95dc970b74767f19372d61af8", "hash": "sha256-5d1c...",
   "deps": {"vecs": "1.0.0"}, "capabilities": ["fs"], "yanked": false}]}
```

  A version has either `git` + `tag` + `rev` (the files are in that repository at that commit) or `dl`, a URL
  (absolute, or relative to the index) that gives `{"files": {"PATH": "BASE64", ...}}`. Packages of an index depend
  only on packages of the same index, by minimum version. Published versions never change; yanking only sets
  `"yanked": true`.
- `search.json`: `[{"name", "description", "version"}]` for `fledge search`.

### The GitHub index

A public repository `chromealex/fledge-index` with the files above, read sparsely from raw.githubusercontent.com.
Packages stay in their own repositories, versions are their tags. Publishing is a pull request that adds a version
to `packages/NAME.json` (`fledge publish` prints it); a GitHub Actions workflow checks it with a Fledge program:
the JSON shape, the name rules, that no published version changed or vanished, and the hash, by fetching the tag
with `fledge hash URL@TAG`. Yanking is a pull request that sets `yanked`. A GitHub Pages site with a search page and
search.json is built from the index on each merge. The local fledge-index/ folder is a development copy. The live index has its own repository.

### The registry server (later option)

registry/main.fdg is a registry in Fledge (std http): it serves the same index files and adds an API.

| Request | Answer |
|---|---|
| `GET /config.json`, `GET /packages/NAME.json`, `GET /search.json` | the index files |
| `GET /dl/NAME/VERSION` | `{"files": {...}}`, with header `x-fledge-hash` |
| `GET /api/v1/search?q=TEXT` | the matching entries of search.json |
| `POST /api/v1/publish` with `Authorization: Bearer TOKEN` | body `{"name", "entry", "files"}`; 201, or 400/401/403/409 |
| `POST /api/v1/yank` with the token | body `{"name", "version", "yanked"}` |

The server computes the hash from the files itself and refuses an entry with another one. The first token to publish
a name owns it; only the owner publishes new versions or yanks. Tokens are stored as SHA-256 only.

## Threat model

What fledge defends against: an author, index or host that changes what a version means, hides something, or sends
data made to write files, run commands or leak secrets on the machine that fetches; a package of a look-alike or
private name; a changed cache. Everything below fails closed: an error with a code, nothing stored, fledge.toml and
fledge.lock as before.

| Who | Trusted for | Not trusted for |
|---|---|---|
| your fledge.toml, fledge.lock, deps/ and program | what the project asks for | well-formed values: each is checked again when read. A change to fledge.lock in a pull request needs the same review as code: whoever can change both lock and hash chooses the code |
| the index | which repository and hash a name and version has, the first time | changing a version that the fledge.lock of the project knows; addresses on this machine; names other than its own |
| git hosts and download servers | nothing but being there | contents: the hash of the lock or index decides. Without an index entry the first fetch decides (trust on first use) |
| the cache (`~/.fledge`) | nothing | the files of packages are hashed again before every use (the copies of indexes and the git mirrors are not: the hashes of fledge.lock decide what is used). It belongs to your user: a program that runs as you can change it, and fledge as well |
| a package | its own code in your program | anything while it is fetched: nothing of it runs then |
| environment of the command | `FLEDGE_*`, proxies, ssh and certificates of git, your settings of git and curl (`.curlrc`) | `GIT_DIR` and the like, which a git hook sets: they are cleared |

What is refused:

- FDG0026, contents differ: the same version with other files (moved tag, changed index entry, changed mirror, another
  index), a changed file in the cache or in deps/, a hash that does not fit. Only a pin of a tag or branch that is no
  version moves, and only with `fledge update`. A changed cache is fetched again; deps/ is never overwritten by `fetch`.
- FDG0027, data refused. Addresses: only `https`, `ssh`, `file` and paths (`http` only to this machine itself), no
  password in them, no control characters, spaces or quotes, no `-` first, no network share (`//host/dir`). Hashes: exactly `sha256-` and 64 lower-case
  digits, `rev` exactly a full commit; a missing one is an error. Names: the rule above, and no Windows device (`con`,
  `nul`, `com1`). Files: no links, submodules, special files, `..`, `.git`, `\`, `:`, names that differ only in case,
  in the form of a letter (`é` as one character or two, `ß` and `ss`) or in characters that cannot be seen, characters newer than Unicode 17,
  names that Windows changes; at most 20,000 files, 256 MiB, paths of 200 bytes and 32 folders; fledge.toml 1 MiB,
  an index file 16 MiB, 5,000 versions in one resolution.
- Names: a package that comes from a host cannot name paths of this machine. A package of one index cannot bring
  in names of another: a private name is never looked up in the public index by accident. `fledge add` refuses
  a name (of an index or a git package) that looks like a standard module or a dependency you have (`js0n`, `vect0rs`); `--as NAME` says it is meant.
- Folders: fledge writes only in its cache and in deps/, never through a link, and `remove` deletes only folders that
  the lock names. Files are made under another name and moved, so an interrupted or second command leaves no half. After a power cut a stored file may be empty: its hash shows that, and `fetch` (or `vendor` for deps/) makes it again.
- git gets its repository by name, no prompts, hooks or templates; your own git settings apply (ssh, proxy, credentials). curl gets no redirect to another protocol. A
  registry token goes only to the host of the index, over https or to this machine, and follows no redirect.
- `publish` takes only files that git tracks, so an ignored `.env` stays at home.
- A package that uses a capability it does not declare does not compile (FDG0028, above).
- `link "x.c"` and `link "x.js"` in a package name only files of that package (FDG0009); no other line of a package
  names a file, except `use`. Not checked: what its C files `#include`, also outside the package and its hash.
- Offline (`--offline`, and `check`, `run`, `test`, `build` always): no network at all; what is missing is an error.

What fledge does not protect against: a package that is harmful within what it declares, above all with `ffi` or
`process`: capabilities are a check of declared intent, not a sandbox. C code has all your rights, which is why
fledge does not check what it includes; an author whose account is taken over (hashes pin content, they do not say
who made it; there are no signatures yet); bugs in git, curl or a C compiler; another program of your user that
changes the cache between check and compile; names that no rule finds similar. Look at `new_capabilities` of `fledge add` and `update`, and at the code.

tests/package_security.sh tries each of these with local repositories and a local index.

## Not yet

Pre-release versions, several majors of one package side by side, private registries with credentials for
downloads, signatures (the hash pins content but not who made it), and a mirror of git sources in the index.
