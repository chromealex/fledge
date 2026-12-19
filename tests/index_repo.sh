#!/bin/bash
# The prepared package index (fledge-index/, EXPERIMENTAL): its validator on good and bad pull requests, and its site.
# Usage: tests/index_repo.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
command -v git > /dev/null || { echo "SKIP index_repo: no git"; exit 0; }
exec bash "$here/../fledge-index/tests/run.sh" "$fledge"
