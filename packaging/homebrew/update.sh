#!/bin/bash
# Fills version and sha256 of packaging/homebrew/fledge.rb from the SHA256SUMS of a GitHub release (draft or published;
# a draft needs `gh auth login` with access to the repository).
# Usage: packaging/homebrew/update.sh VERSION [SHA256SUMS file]
set -euo pipefail
cd "$(dirname "$0")"
v=${1:?usage: update.sh VERSION [SHA256SUMS]}
v=${v#v}
sums=${2:-}
if [ -z "$sums" ]; then
    sums=$(mktemp); trap 'rm -f "$sums"' EXIT
    gh release download "v$v" --repo chromealex/fledge --pattern SHA256SUMS --output "$sums" --clobber
fi
python3 - "$v" "$sums" <<'PY'
import re, sys
v, sums = sys.argv[1], sys.argv[2]
sha = {l.split()[1]: l.split()[0] for l in open(sums) if l.strip()}
f = open("fledge.rb").read()
f = re.sub(r'version "[^"]*"', f'version "{v}"', f, count=1)
def fill(m):
    name = m.group(1) + ".tar.gz"
    if name not in sha:
        sys.exit(f"no {name} in SHA256SUMS")
    return f'{m.group(0).split(chr(10))[0]}\n      sha256 "{sha[name]}"'
f = re.sub(r'url "[^"]*/(fledge-[a-z0-9_-]+)\.tar\.gz"\n\s*sha256 "[0-9a-f]*"', fill, f)
open("fledge.rb", "w").write(f)
print("fledge.rb: version", v)
PY
