#!/bin/bash
# Checks `fledge lsp` over JSON-RPC (tests/lsp/client.py), and the TextMate grammar on every .fdg of the repo.
# Usage: tests/lsp.sh [path to fledge]
repo=$(cd "$(dirname "$0")/.." && pwd)
fledge=$(realpath "${1:-$repo/target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
python3 "$repo/tests/lsp/client.py" "$fledge" "$dir" || bad=1
python3 "$repo/tests/lsp/grammar.py" "$repo" || bad=1
# the VS Code extension carries a copy of the grammar
cmp -s "$repo/editors/textmate/fledge.tmLanguage.json" "$repo/editors/vscode/syntaxes/fledge.tmLanguage.json" || { echo "FAIL editors/vscode/syntaxes/fledge.tmLanguage.json differs from editors/textmate"; bad=1; }
# the JSON-RPC library of the extension, once `npm install` ran in editors/vscode
if command -v node >/dev/null && [ -d "$repo/editors/vscode/node_modules/vscode-jsonrpc" ]; then
    mkdir -p "$dir/js"
    node "$repo/editors/vscode/test/protocol.js" "$fledge" "$dir/js" || bad=1
else
    echo "SKIP vscode-jsonrpc test: no node, or no editors/vscode/node_modules (npm ci --ignore-scripts there)"
    # CI installs it for one job
    [ -z "$FLEDGE_TEST_JSONRPC" ] || { echo "FAIL the vscode-jsonrpc test was left out, and FLEDGE_TEST_JSONRPC is set"; bad=1; }
fi
[ $bad = 0 ] && echo "lsp tests passed"
exit $bad
