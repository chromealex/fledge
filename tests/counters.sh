#!/bin/bash
# Counters in loops (`n += 1` in `for i in 0..k` or `for x in xs`): release builds check once before the loop
# that they cannot overflow, and then add without checks (fast::counters). An overflow must still stop the
# program at the same round, after what the rounds before printed, in all modes; counters that the check does not
# cover keep their checks.
# Usage: tests/counters.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
script_dir=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
cat > p.fdg <<'FLEDGE'
fn up(start: int, k: int) -> int {
	var c = start
	for i in 0..k {
		if i == 1 {
			print("round 1")
		}
		c += 1
	}
	return c
}

fn each(start: int, k: int) -> int {
	let xs: [int] = []
	for i in 0..k {
		push(xs, i % 3)
	}
	var c = start
	for x in xs {
		if x > 0 {
			c += 2
		} else {
			c += 1
		}
	}
	return c
}

fn down(start: int, k: int) -> int {
	var c = start
	for i in 0..k {
		c -= 3
	}
	return c
}

fn both_ways(start: int, k: int) -> int {
	var c = start
	for i in 0..k {
		if i % 2 == 0 {
			c += 1
		} else {
			c -= 1
		}
	}
	return c
}

fn by_var(start: int, k: int) -> int {
	var c = start
	let step = k / k
	for i in 0..k {
		c += step
	}
	return c
}

fn twice(start: int, k: int) -> int {
	var c = start
	for i in 0..k {
		c += 1
		c *= 1
	}
	return c
}

fn nested(start: int, k: int) -> int {
	var c = start
	for i in 0..k {
		for j in 0..k {
			c += 1
		}
	}
	return c
}

fn stops(start: int, k: int) -> int {
	var c = start
	for i in 0..k {
		if i == 3 {
			break
		}
		c += 1
	}
	return c
}

fn main() {
	let a = args()
	let start = int(a[1])
	let k = int(a[2])
	let r = match a[0] {
		"up" => up(start, k)
		"each" => each(start, k)
		"down" => down(start, k)
		"both" => both_ways(start, k)
		"var" => by_var(start, k)
		"twice" => twice(start, k)
		"nested" => nested(start, k)
		_ => stops(start, k)
	}
	print(r)
}
FLEDGE
"$fledge" fmt p.fdg > /dev/null
"$fledge" build p.fdg -o fast > /dev/null && "$fledge" build --release p.fdg -o release --emit-c release.c > /dev/null || { echo "FAIL build"; exit 1; }
grep -q "tn_counts(v" release.c || { echo "FAIL: no counter is checked before its loop"; bad=1; }
for mode in run interpret build release; do
    case $mode in run) cmd=("$fledge" run p.fdg);; interpret) cmd=("$fledge" run --interpret p.fdg);; build) cmd=(./fast);; *) cmd=(./release);; esac
    # name, arguments, wanted output (| for a line break) or runtime error code after that output
    while read -r name f start k want; do
        out=$("${cmd[@]}" "$f" "$start" "$k" 2>&1 | tr '\n' '|')
        case $want in
            *FDG*) [[ $out == "${want%FDG*}"*"\"code\":\"FDG${want##*FDG}\""* ]] ;;
            *) [ "$out" = "$want|" ] ;;
        esac || { echo "FAIL [$mode] $name: $out"; bad=1; }
    done <<'CASES'
up-fits up 2147483640 7 round 1|2147483647
up-over up 2147483640 8 round 1|FDG1017
up-empty up 2147483647 0 2147483647
up-negative-rounds up 2147483647 -5 2147483647
each-fits each 2147482000 600 2147483000
each-over each 2147483000 1000 FDG1017
each-small each 0 1000 1666
down-fits down -2147483645 1 -2147483648
down-over down -2147483645 2 FDG1017
both-fits both 2147483646 5 2147483647
both-over both 2147483647 2 FDG1017
var-fits var 2147483640 7 2147483647
var-over var 2147483640 8 FDG1017
twice-over twice 2147483640 8 FDG1017
nested-fits nested 2147483547 10 2147483647
nested-over nested 2147483547 11 FDG1017
break-fits stops 2147483644 1000 2147483647
break-over stops 2147483645 1000 FDG1017
CASES
done
python3 "$script_dir/linear_index.py" "$fledge" || bad=1
[ $bad = 0 ] && echo "counter tests passed"
exit $bad
