#!/bin/bash
# The prepared package index (fledge-index/, EXPERIMENTAL): its validator on good and bad pull requests, and its site.
# Usage: tests/index_repo.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
case $(uname -s) in MINGW* | MSYS*) echo "SKIP index_repo: not checked on Windows yet (symbolic links, MSYS paths)"; exit 0;; esac
command -v git > /dev/null || { echo "SKIP index_repo: no git"; exit 0; }
exec bash "$here/../fledge-index/tests/run.sh" "$fledge"
