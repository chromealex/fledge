# Compatibility in 1.x

What a Fledge 1.x release may change, and what it may not. The list of what is stable and what is experimental
is `fledge spec stability`; this page is the rules around it. The same text is COMPATIBILITY.md in the repository.

## Versions

One version number covers the language, the standard modules and the `fledge` command, as they ship in one binary
(`fledge --version`). It follows semver:

- **2.0** (major): anything stable may change. Only a major release breaks a stable program.
- **1.N** (minor): new built-ins, module functions, types, commands, flags, warnings and error codes; deprecations;
  changes to experimental parts; new editions; changes to the `fledge fmt` style.
- **1.N.P** (patch): fixes only, see the last section.

## What 1.x keeps

A program that uses only stable parts, that `fledge check` accepts and that runs on 1.0 is accepted and prints the
same on every 1.x release. For the command line, stable means:

- the commands and flags that `fledge spec tools` lists as stable, and their exit codes (0, 1, 2, 101, `exit(code)`);
- the JSON of `check`, `fix`, `test`, `run` errors and `outline --calls`: no field is removed, renamed or changes type.
  New fields may appear; read JSON by name and ignore what you do not know. The order of fields is not promised.
- Not stable: human text (`--help`, `--time`, the wording of messages), and everything marked experimental.

Experimental parts are outside the promise: they may change in any minor release. The change is in the CHANGELOG,
with a `fledge fix` rewrite where one is possible. Using one is never an error; nothing marks it in your program.

A stable enum of a module does not gain variants in 1.x, unless its page says it may (then a `match` needs `_`).

## Error codes

FDG codes are never reused and never renumbered. A code keeps its meaning: a mistake that gives FDG0005 on 1.0
gives FDG0005 on every 1.x. New checks get new codes. The message text, the fix, the place it points to and
`more_lines` may change in any release, patches included: match on `code`, not on `message`.

## Deprecation

Stable features are removed only in 2.0 or a new edition, and only after a deprecation:

1. A minor release 1.N makes the old form give a warning with a code of its own (FDG2xxx, listed in
   `fledge spec codes`), with a fix where the new form is mechanical. The page says "deprecated since 1.N".
2. The old form keeps working the same in every later 1.x release; it stays deprecated for at least one minor
   release before an edition or 2.0 removes it.
3. `fledge fix FILE` applies the fixes of the warnings, so one command moves a program to the new form.

Experimental features get the same warning when possible, for at least one minor release, but may change without one.
Earlier rewrites of this kind are explicit flags, such as `fledge fix --migrate-float` (spec/numbers.md).

## Editions

An edition is a set of language rules that a project picks, as in Rust. 1.0 is edition 2026, and every 1.x compiler
keeps compiling edition 2026 the same way. 1.0 reads no project file: every program is edition 2026.

A later edition is chosen per project with `edition = "20xx"` in `fledge.toml` next to the main file:

```toml
edition = "2028"
```

A new edition may make a contextual word a keyword, turn a deprecated form into an error, or change a default. It
never changes what an older edition's program means, and files of different editions build into one program.
`fledge fix --edition 20xx FILE` rewrites the program and sets the field; what it cannot rewrite it reports as
errors with places. Editions come in minor releases. The file and `fix --edition` arrive with the first edition
after 2026; until then there is nothing to choose.

## Binary interface of `@export` libraries

The C interface of `fledge build --lib` (spec/export.md) and libfledge (include/fledge.h) is experimental in 1.0.

- Promised: a library and the header made by the same build work together, and two Fledge libraries, from the
  same or different Fledge versions, link into one program (only exported names are global; each carries its runtime).
- Not promised: that a host built against the header of one Fledge version works with a library from another
  version, even a patch release. After upgrading Fledge, rebuild the library and recompile the host with its
  new header. The layout of `fl_*` types, the order of struct fields and the names of the error functions may change.
- Fledge code has no binary interface of its own: a program is always built from source, so there is nothing to
  keep compatible between Fledge modules. The layout of interface values is opaque, so 1.1 can add vtables.

## Patch releases

A patch release 1.N.P may change only:

- bugs: where the compiler, a mode or a module differs from the spec, the spec wins, even if output changes;
- crashes, miscompiles and security problems; a stricter check only when the old code was undefined or unsafe;
- speed, memory use, binary size; message texts and fixes; documentation.

It adds no syntax, built-ins, module functions, commands, flags or warnings, and `fledge fmt` leaves files that
1.N.0 formatted as they are.
