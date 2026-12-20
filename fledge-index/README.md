# fledge-index (development copy)

The package index of [Fledge](https://github.com/chromealex/fledge): one JSON file per package in `packages/`.
Packages live in their own git repositories; a version is a git tag. Fledge reads this index sparsely, one file
at a time, from `https://raw.githubusercontent.com/chromealex/fledge-index/main/` (the default of `fledge add NAME`;
override with `FLEDGE_INDEX` or `[registry] index` in fledge.toml). The format is in `fledge spec packages`.

Status: EXPERIMENTAL. The [public index](https://github.com/chromealex/fledge-index) and
[search site](https://chromealex.github.io/fledge-index/) are live. Changes here apply to the development copy only.

## Add a package or a version

1. In your package: `fledge.toml` with `[package] name` and `version`, the file `NAME.fdg` at the top
   (`use NAME` loads it), dependencies only on packages of this index (`dep = "1.0.0"`), and `capabilities` if its
   code uses files, the network, other programs, C and so on (`fledge spec packages`).
2. Commit, tag the commit `vX.Y.Z` (the version of fledge.toml), push the tag to a public https git repository.
3. Run `fledge publish` there: it prints the entry, with the commit (`rev`) and the content hash.
4. Open a pull request that adds the entry to `packages/NAME.json` (a new file for a new package; see
   `examples/hello.json` and `schema/package.schema.json`).

The `validate` workflow checks the pull request with `tools/validate.fdg`, using the tools of the base branch:

- the JSON shape, names (lower-case letters, digits, `_`; not a standard module of Fledge), versions `X.Y.Z`;
- the file name is the package name; no version is listed twice;
- versions already published do not change or vanish; only `"yanked"` may change; packages are not removed;
- each new version: `git` is https, the tag is fetched with `fledge hash URL@TAG`, and its commit, content hash,
  package name, version, dependencies and capabilities must be those of the entry; dependencies are in the index;
- a program that uses the new version compiles, so its code uses no capability that it does not declare (FDG0028).

Nothing of a package runs during the check: files are read from git and compiled, not started.

## Yank

A pull request that sets `"yanked": true` on a version. `fledge add` and `fledge update` then skip it; projects that
locked it still build.

## Search

On each merge the `pages` workflow builds a site with a search page, `search.json` (read by `fledge search`) and a
copy of `packages/` (`tools/site.fdg`).

## Tests

`tests/run.sh PATH-TO-FLEDGE` runs the validator on good and bad pull requests made from local git repositories
(new package, new version, dependency, yank; changed hash, wrong commit, moved tag, bad names, standard-module name,
removed or changed versions, unknown dependency, duplicates, bad JSON, local URLs) and builds the site.
