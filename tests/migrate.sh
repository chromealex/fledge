#!/bin/bash
# `fledge fix --migrate-float` rewrites the old 64-bit `float` of code to f64, but not in comments or text.
# Usage: tests/migrate.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
cat > a.fdg <<'X'
#!/usr/bin/env fledge
// a float in a comment
fn half(x: float) -> float {
    return x / 2.0
}
fn main() {
    let xs: [float] = [float(1), 2.5]
    print($"float {half(float(len(xs)))} {is_float("1.5")}")
}
X
cat > want.fdg <<'X'
#!/usr/bin/env fledge
// a float in a comment
fn half(x: f64) -> f64 {
    return x / 2.0
}
fn main() {
    let xs: [f64] = [f64(1), 2.5]
    print($"float {half(f64(len(xs)))} {is_f64("1.5")}")
}
X
"$fledge" fix --migrate-float a.fdg > out || { echo "FAIL migrate"; cat out; exit 1; }
cmp -s a.fdg want.fdg || { echo "FAIL migrate"; diff a.fdg want.fdg; exit 1; }
[ "$("$fledge" run a.fdg)" = "float 1.0 true" ] || { echo "FAIL run after migrate"; exit 1; }
