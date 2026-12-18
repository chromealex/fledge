# Fledge for VS Code

Highlighting for `.fdg` files and the language server of the `fledge` command (`fledge lsp`):
errors and warnings as you type (the same as `fledge check`), their fixes as quick fixes and
"Fix all" (`fledge fix`), formatting on save (`fledge fmt`, tabs), hover with types, go to
definition, the outline, and completion of names, fields and module functions.

Needs `fledge` on the PATH, or its full path in the setting `fledge.path`.

Install from the repository: `cd editors/vscode && npm install && npx @vscode/vsce package --out fledge.vsix`,
then `code --install-extension fledge.vsix`. See spec/editors.md.
