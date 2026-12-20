# Inventory: what AI tools need from Fledge (roadmap 18)

19 December 2026. Commands and their JSON: spec/agents.md (EXPERIMENTAL). "No" means: not planned, with the reason.

| An agent needs | What there is | When |
|---|---|---|
| To learn the language | `skills/fledge/SKILL.md` (about 5,000 tokens), `fledge spec [PAGE]`, pages for people from other languages | in 1.0 |
| One page or section, as data | `fledge spec --json PAGE [SECTION]` | in 1.0 |
| Instructions in a new project | `AGENTS.md`, written by `fledge init` | in 1.0 |
| Errors it can act on | JSON with code, place and fix; `fledge explain` with a failing and a fixed example | in 1.0 |
| Repairs without a model | `fledge fix`; `--preview` shows the edits and writes nothing | in 1.0 |
| One function with what it needs | `fledge context NAME` | in 1.0 |
| The headers of a file or module | `fledge context FILE`, `fledge api`, `fledge outline` | in 1.0 |
| Definitions, uses, callers, tests | `fledge query`, from the checker, also through interfaces and operators | in 1.0 |
| Direct and indirect dependencies of a definition | `fledge query dependencies NAME` and the same query through MCP | in 1.0 |
| What a change reaches | `fledge impact` for names, lines or a diff | in 1.0 |
| One answer to "is it right?" | `fledge verify`: check, format, tests; `--changed` runs only the tests a change reaches | in 1.0 |
| These as tools of a client | `fledge mcp` over stdio; reads only, unless started with `--allow-write` or `--allow-run` | in 1.0 |
| Protection from text in code and packages | size limits, invisible characters shown, a folder limit; the pages say that output is data | in 1.0 |
| Style and likely mistakes, coverage, state of the machine | `fledge lint`, `test --coverage`, `fledge doctor` | in 1.0 |
| Stable JSON | fields may still be added or change while it is EXPERIMENTAL | in 1.x |
| Proof that it helps | token counts against whole files and `grep` (spec/agents.md); tasks with real models: design in bench/ai/README.md | in 1.x |
| Rename across files | nothing yet; `fledge query uses` lists the places, and the checker finds what was missed | in 1.x |
| Faster answers in very large projects | each command checks the program anew; `fledge mcp` keeps nothing between calls | in 1.x |
| Uses that the checker cannot see | calls from C and tests that depend on a file are not found; the page says so | in 1.x |
| Search by meaning | needs a model or an index; `query` and `grep` cover names | no |
| A model inside the compiler | costs, keys and network; agents bring their own | no |
| MCP over the network | a server with the rights of the user; stdio is enough for local clients | no |
| A sandbox for what `--allow-run` starts | tests run with limits by capability and time, but that is no sandbox; use one of the system | no |
