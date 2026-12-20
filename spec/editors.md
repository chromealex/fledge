# Editors

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`fledge lsp` is a language server: it speaks the Language Server Protocol (JSON-RPC) over standard input and
output. Any editor with an LSP client can use it. It has no options; it ends at `exit` or when its input closes.

| Feature | What it gives |
|---|---|
| diagnostics | the errors and warnings of `fledge check` while you type, with their FDG codes; warnings (FDG2xxx) as warnings. Errors of other files of the program show at the top of the file |
| code actions | each fix of `fledge check` as a quick fix; "Apply all fixes" (`source.fixAll.fledge`) does what `fledge fix` does to the file |
| formatting | `fledge fmt` of the whole file (tabs) |
| hover | the type of a variable, parameter, field or expression; the header and the comment above a function, struct, enum or constant |
| go to definition | of variables, parameters, fields, functions, types, constants and enum variants, also in other files; on a `use` line, the file |
| document symbols | functions, structs with their fields, enums with their variants, constants and tests |
| completion | after `name.`: the items of a used file, the fields of a struct variable, the variants of an enum; else variables of the function, items of the file, used files, built-ins, types and keywords |

The server checks the text in the editor, also of other open files of the same program, not the text on disk.
Hover, definition and completion use the last check, so they work on a file with errors too, as far as it parses.
Positions count UTF-16 units, as LSP wants; `fledge check` counts characters.

## VS Code

editors/vscode is the extension: highlighting, the language server, format on save, tabs. It comes from the repository,
not with a release: https://github.com/chromealex/fledge/tree/main/editors/vscode

```text
cd editors/vscode
npm install
npx @vscode/vsce package --out fledge.vsix
code --install-extension fledge.vsix
```

It runs `fledge lsp`, so `fledge` must be on the PATH, or set `fledge.path` to its full path.
"Fledge: Restart Language Server" starts it again, for example after building a new fledge.
`fledge.trace.server` set to `messages` logs the traffic in the Output panel.

## Other editors

editors/textmate/fledge.tmLanguage.json (from the repository: https://github.com/chromealex/fledge/tree/main/editors/textmate)
is a TextMate grammar (scope `source.fledge`) for editors that read
them: Sublime Text, TextMate, JetBrains IDEs (TextMate Bundles), Zed and others. Strings as in C#: `"..."`,
`$"..{x}.."` with the value highlighted as code, `@"..."` and `$@"..."` over several lines.

Neovim 0.11:

```lua
vim.filetype.add({ extension = { fdg = "fledge" } })
vim.lsp.config("fledge", { cmd = { "fledge", "lsp" }, filetypes = { "fledge" }, root_markers = { ".git" } })
vim.lsp.enable("fledge")
```

Helix (languages.toml):

```toml
[language-server.fledge]
command = "fledge"
args = ["lsp"]

[[language]]
name = "fledge"
scope = "source.fledge"
file-types = ["fdg"]
comment-token = "//"
indent = { tab-width = 4, unit = "\t" }
language-servers = ["fledge"]
auto-format = true
```

Emacs (eglot): `(add-to-list 'eglot-server-programs '(fledge-mode "fledge" "lsp"))`.

## Tests

tests/lsp.sh drives `fledge lsp` with JSON-RPC requests (tests/lsp/client.py), checks the grammar on snippets
and on every .fdg of the repository (tests/lsp/grammar.py, a small TextMate tokenizer), and, after `npm install`
in editors/vscode, talks to the server with the JSON-RPC library of the extension (editors/vscode/test/protocol.js).
