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

In 1.0 only the core of the language is stable (the owner, 22 Dec 2026): SPEC.md and the pages that
`fledge spec stability` marks stable. A program that uses only those, that `fledge check` accepts and that runs on
1.0 is accepted and prints the same on every 1.x release. The standard modules, the command line and the C ABI of
`@export` libraries are experimental in 1.0; a later 1.x release may make parts of them stable. Even so:

- `fledge check`, `run`, `build` and `test` keep their exit codes (0, 1, 2, 101, `exit(code)`);
- the JSON of `check`, `fix`, `test`, `run` errors and `outline --calls` gains fields, but none is removed, renamed
  or changes type. Read JSON by name and ignore what you do not know. The order of fields is not promised.
- Human text (`--help`, `--time`, the wording of messages) is never promised.

Experimental parts are outside the promise: they may change in any minor release. The change is in the CHANGELOG,
with a `fledge fix` rewrite where one is possible. Using one is never an error; nothing marks it in your program.

When a standard module becomes stable, the promise covers the public names that its `fledge spec` page documents.
A public name that no page documents can be used, but may change or disappear in any release, patches included. Anything under an
`internal/` folder is never covered.

A stable enum of a module does not gain variants in 1.x, unless its page says it may (then a `match` needs `_`).

After `random.seed(n)` the values are the same in every build mode and on every platform of one Fledge version.
Another minor version may give other values; a patch release does not change them.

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

An edition is a set of language rules that a project picks, as in Rust. This is the plan for breaking syntax without
2.0; 1.0 has one edition, 2026, and no code for choosing: every program is edition 2026, and an `edition` key in
`fledge.toml` is ignored. Do not write one yet. Every 1.x compiler keeps compiling edition 2026 the same way.

The first edition after it comes in a minor release, together with the key and the migration:

```toml
[package]
edition = "2028"
```

- Without the key a project stays on 2026. Each package has its own edition; they build into one program.
- A new edition may make a contextual word a keyword, turn a deprecated form into an error, or change a default.
- `fledge fix` will rewrite a program for the new edition and report as errors with places what it cannot rewrite.

## Binary interface of `@export` libraries

The C interface of `@export` libraries (`fledge build --lib` and the generated headers) is experimental in 1.0. It is
ABI 1: each generated library provides an `abi_version` query with its library prefix, and it returns 1.
The number covers the C calling convention, the layout of structs and `fl_*` types, the error protocol and the
lifetime rules on the same target. The host also needs a compatible version of the library's own API.
See `fledge spec export`. libfledge (include/fledge.h) is still experimental.

- A 1.x release that has to change the ABI gives it a new number. A host that compares `abi_version` stops before
  its first call instead of calling a library of another ABI.
- While the ABI stays 1, a host compiled against the header of a library works with that library rebuilt by a later
  release, if the library's own exported functions and structs did not change. Two Fledge libraries link into one
  program (only exported names are global).
- The provider side of native plugins (`FDG_PLUGIN_ABI` 1 in the header of `fledge bind --plugin`) is experimental
  too; a change of its table layout gives it a new number. Which interfaces can be plugins may still grow (`fledge spec interfaces`).
- Fledge code has no binary interface of its own: a program is always built from source, so there is nothing to
  keep compatible between Fledge modules. The layout of interface values is opaque, so plugins can add implementations through vtables.

## Patch releases

A patch release 1.N.P may change only:

- bugs: where the compiler, a mode or a module differs from the spec, the spec wins, even if output changes;
- crashes, miscompiles and security problems; a stricter check only when the old code was undefined or unsafe;
- speed, memory use, binary size; message texts and fixes; documentation.

It adds no syntax, built-ins, module functions, commands, flags or warnings, and `fledge fmt` leaves files that
1.N.0 formatted as they are.
