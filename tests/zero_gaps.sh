#!/bin/bash
# Three mistakes from the Fledge vs Zero repair set (bench/zero/repair), none silent in Fledge, in all four modes
# (run, run --interpret, build, build --release). Programs: tests/fuzz/seeds/zero_gap_*.fdg.
# 1. a byte compared with a one-letter str: compile error FDG0006, `fledge fix` writes '-'
# 2. a write that fails: FDG1014 at run time, nothing after it runs (Fledge has no write result to ignore)
# 3. an int sum that a loop with literal bounds takes past 32 bits: warning FDG2005 with the fix `: long`;
#    unfixed it stops with FDG1017 at run time
# 5. fs.write and fs.append return failures (missing folder, permission denied, /dev/full where it exists) as errors
# Usage: tests/zero_gaps.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
seeds=$(cd "$(dirname "$0")/fuzz/seeds" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }

# out FILE MODE: stdout and exit code of the program in one of the four modes
out() {
	case $2 in
	run) "$fledge" run "$1" 2>&1 ;;
	interp) "$fledge" run --interpret "$1" 2>&1 ;;
	fast) "$fledge" build "$1" -o prog >/dev/null 2>&1 && ./prog 2>&1 ;;
	release) "$fledge" build --release "$1" -o prog >/dev/null 2>&1 && ./prog 2>&1 ;;
	esac
	echo "exit $?"
}
modes="run interp fast release"

# 1
cp "$seeds/zero_gap_byte_vs_str.fdg" a.fdg
c=$("$fledge" check a.fdg)
echo "$c" | grep -q '"code":"FDG0006"' || fail "1: check: $c"
echo "$c" | grep -q "\"replace_with\":\"'-'\"" || fail "1: no fix to '-': $c"
"$fledge" fix a.fdg >/dev/null
for m in $modes; do
	o=$(out a.fdg $m)
	[ "$o" = $'dash\nexit 0' ] || fail "1 $m after fix: $o"
done

# 2
cp "$seeds/zero_gap_write_fail.fdg" b.fdg
for m in $modes; do
	o=$(out b.fdg $m)
	echo "$o" | grep -q FDG1014 || fail "2 $m: no FDG1014: $o"
	echo "$o" | grep -q after && fail "2 $m: went on after the failed write: $o"
	echo "$o" | grep -q "exit 101" || fail "2 $m: exit code: $o"
done

# 3
cp "$seeds/zero_gap_int_sum.fdg" c.fdg
c=$("$fledge" check c.fdg)
echo "$c" | grep -q '"code":"FDG2005"' || fail "3: no FDG2005: $c"
for m in $modes; do
	o=$(out c.fdg $m)
	echo "$o" | grep -q FDG1017 || fail "3 $m: no FDG1017: $o"
done
"$fledge" fix c.fdg >/dev/null
grep -q 'var total: long = 0' c.fdg || fail "3: fix: $(cat c.fdg)"
[ "$("$fledge" check c.fdg)" = '{"ok":true}' ] || fail "3: check after fix: $("$fledge" check c.fdg)"
for m in $modes; do
	o=$(out c.fdg $m)
	[ "$o" = $'3000000000\nexit 0' ] || fail "3 $m after fix: $o"
done
# no warning when the sum stays in range, the bounds are not literals, or the step is conditional
cat > d.fdg <<'FLEDGE'
fn main() {
	var a = 0
	for i in 0..2000 {
		a += 1000000
	}
	var b = 0
	let n = len(args()) + 3000
	for i in 0..n {
		b += 1000000
	}
	var c = 0
	for i in 0..3000 {
		if i < 10 {
			c += 1000000
		}
	}
	print(a + c)
}
FLEDGE
c=$("$fledge" check d.fdg)
[ "$c" = '{"ok":true}' ] || fail "4: unexpected: $c"

# 5. fs.write and fs.append return a failure as an error value (write_file stops the program)
mkdir -p ro && chmod 555 ro
# Windows has no read-only folders: the file itself is read-only there
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo old > ro/x.txt; chmod 444 ro/x.txt ;; esac
cat > w.fdg <<'FLEDGE'
use fs

fn try(path: str) {
	if let _ = fs.write(path, "x") {
		print("wrote " + fs.base(path))
	} else e {
		print("error")
	}
}

fn main() {
	fs.write("out.txt", "a\n")?
	fs.append("out.txt", "b\n")?
	fs.append("new.txt", "c")?
	print(read_file("out.txt") + read_file("new.txt"))
	try("missing/dir/x.txt")
	try("ro/x.txt")
	for p in args() {
		try(p)
	}
	print("after")
}
FLEDGE
full=""
[ -w /dev/full ] && full=/dev/full || echo "SKIP full disk: no /dev/full here"
want=$'a\nb\nc\nerror\nerror'
[ -n "$full" ] && want+=$'\nerror'
want+=$'\nafter'
if [ "$(id -u)" = 0 ]; then
	echo "SKIP permission denied: running as root"
else
	for m in $modes; do
		rm -f out.txt new.txt
		case $m in
		run) o=$("$fledge" run w.fdg $full 2>&1) ;;
		interp) o=$("$fledge" run --interpret w.fdg $full 2>&1) ;;
		fast) "$fledge" build w.fdg -o wprog >/dev/null 2>&1 && o=$(./wprog $full 2>&1) ;;
		release) "$fledge" build --release w.fdg -o wprog >/dev/null 2>&1 && o=$(./wprog $full 2>&1) ;;
		esac
		[ "$o" = "$want" ] || fail "5 $m: $o"
	done
fi
cat > e.fdg <<'FLEDGE'
use fs

fn main() {
	if let _ = fs.write("missing/x.txt", "x") {
	} else e {
		print(e)
	}
}
FLEDGE
o=$("$fledge" run e.fdg)
[ "$o" = "fs: cannot write missing/x.txt: No such file or directory" ] || fail "5: message: $o"
chmod -R u+w ro

[ $bad = 0 ] && echo "zero gaps: ok"
exit $bad
