# Fledge package registry (EXPERIMENTAL)

A registry server written in Fledge (std http, json, crypto, fs). It serves an index in the same JSON as the
git index (spec/packages.md) and takes publish and yank with a token. This is the later option; the planned
1.0 index is a GitHub repository (fledge-index). Nothing is hosted.

```
fledge run registry/main.fdg token alice --data ./regdata     # prints a token; only its SHA-256 is stored
fledge run registry/main.fdg serve --port 8080 --data ./regdata
FLEDGE_INDEX=http://127.0.0.1:8080/ FLEDGE_TOKEN=... fledge publish     # in a package folder
FLEDGE_INDEX=http://127.0.0.1:8080/ fledge add hello
```

Data folder: `index/` (config.json, packages/NAME.json, search.json, served as they are), `files/NAME/VERSION.json`
(the downloads), `owners/NAME`, `tokens`. Writes go to a new file that is then renamed. The server handles one
request at a time, so writes need no locks; put a cache or CDN in front of `index/` and `dl/` for load.
A Postgres store (std postgres) would replace the files in `store` and `load`; not written yet.

Tests: tests/registry.sh (publish, fetch, search, yank, tokens, owners, hash checks, bad requests).
