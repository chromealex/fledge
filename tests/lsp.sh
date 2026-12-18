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
[ $bad = 0 ] && echo "lsp tests passed"
exit $bad
