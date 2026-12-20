#!/bin/bash
# The prepared package index (fledge-index/, EXPERIMENTAL): its validator on good and bad pull requests, and its site.
# Usage: tests/index_repo.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
command -v git > /dev/null || { echo "SKIP index_repo: no git"; exit 0; }
# Export into an empty directory and check each suite against its own source.
root=$(mktemp -d) || exit 1
trap 'rm -rf "$root"' EXIT
python3 "$here/../tools/std_packages.py" "$root/out" 0.1.0 || exit 1
for name in fixed html url vector; do
    pkg="$root/out/fledge-$name"
    cmp "$here/../std/$name.fdg" "$pkg/fledge_$name.fdg" || exit 1
    grep -qx "use fledge_$name as $name" "$pkg/checks.fdg" || exit 1
    (cd "$pkg" && "$fledge" test checks.fdg) || exit 1
done
bash "$here/../fledge-index/tests/run.sh" "$fledge"
