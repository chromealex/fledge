# What existed before stages 18 and 21

The state when Revision 2 was recorded (62a4a692, 18 December 2026, 20:37 MSK), read from the git history, and what each stage
added afterwards. Commits are the first that brought a part; parts may have come into main later with a merge.

## Stage 18: tools for agents

| Asked for | Existed | Added by the stage |
|---|---|---|
| context, query, api, impact, verify | only `fledge outline` and `outline --calls NAME` (9c0db491, 17 Dec), with nothing about changes or tests | d6cb7231, 19 Dec |
| preview of fixes | `fledge fix`, which writes the files at once (f4875d2c, 17 Dec) | `fix --preview`, d6cb7231 |
| spec as JSON | `fledge spec [NAME]` as text (f4875d2c; topic pages 8be4a9c5, 18 Dec) | `spec --json`, d6cb7231 |
| explain | `fledge explain CODE` (8be4a9c5) | nothing new needed |
| MCP | nothing | `fledge mcp`, d6cb7231 |
| AGENTS.md | nothing | 11b2e2b3, 19 Dec; also skills/fledge (3d7d7394) |

`check` and `test` have written JSON from the start.

## Stage 21: developer tools

| Asked for | Existed | Added by the stage |
|---|---|---|
| language server | `fledge lsp`, the TextMate grammar and the VS Code extension (b3f76413, a4f42cf4, 18 Dec) | |
| debug adapter | `build -g`, `--trace`, `fledge dap`, lldb formatters (66eb64c3, 18 Dec) | |
| fmt --check | `fledge fmt --check` (26fac539, 18 Dec) | |
| init, doctor, lint, completion | nothing | c66dcd87, 19 Dec |
| test filter | nothing: `fledge test` ran every test of a file | `--filter`, `--in`, `--list`, c66dcd87 |
| coverage | nothing | `--coverage`, `--lcov`, c66dcd87 |
| JSON reports | `check`, `test` and `outline --calls` wrote JSON | |
| profiling | `--time` for the steps of the compiler only (f4875d2c); nothing for programs | `fledge profile` (in main since 20 Dec): JSON, a table, speedscope, folded stacks and the Chrome trace format |

Also there: `eval`, `repl` and `watch` (fa7d2e22, 17 Dec).
