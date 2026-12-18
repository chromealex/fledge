#!/bin/sh
# Builds both versions of logscope and checks that they print the same report, byte for byte.
#   bench/flagship/same.sh [DIR]      DIR defaults to bench/flagship/data/small (made with gen.py if missing)
set -e
here=$(cd "$(dirname "$0")" && pwd)
root=$here/../..
dir=${1:-$here/data/small}
[ -f "$dir/access.jsonl" ] || python3 "$here/gen.py" "$dir" --access 20000 --app 15000 --users 2000
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"$root/target/release/fledge" build --release "$here/fdg/logscope.fdg" -o "$tmp/fdg" > /dev/null
(cd "$here/rs" && PATH=$HOME/.cargo/bin:$PATH cargo build --release --offline -q)
for a in "" "--since 2026-03-14T06" "--until 2026-03-15T12 --top 3 --routes 4 --bots"; do
	"$tmp/fdg" "$dir" $a > "$tmp/f.json"
	"$here/rs/target/release/logscope" "$dir" $a > "$tmp/r.json"
	cmp "$tmp/f.json" "$tmp/r.json"
done
echo "same report, $(wc -l < "$tmp/f.json") lines"
