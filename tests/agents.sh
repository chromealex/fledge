#!/bin/bash
# `fledge context`, `query`, `api`, `impact`, `verify`, `fix --preview`, `spec --json` and `fledge mcp` (spec/agents.md).
# Usage: tests/agents.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
python3 tests/agents.py "$fledge"
