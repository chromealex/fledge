#!/bin/bash
# A program with very many errors or very long lines: the output stays short, counts what it leaves out and keeps the order
# of the file; `fledge fix` and the language server still work with every error. tests/many_errors/check.py has the cases.
# Usage: tests/many_errors.sh [path to fledge]
root=$(cd "$(dirname "$0")/.." && pwd)
fledge=$(realpath "${1:-$root/target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
python3 "$root/tests/many_errors/check.py" "$fledge" "$dir" && echo "many errors: fine"
