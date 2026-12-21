#!/bin/bash
# The spec pages: every code block compiles, every FDG code the compiler or runtime can give has an entry in
# spec/codes.md whose example gives that code, and `fledge spec NAME` / `fledge explain CODE` print the pages.
# Usage: tests/spec.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL

# 1. code blocks of SPEC.md and spec/ (not spec/from/, whose pages show other languages too)
pages=(SPEC.md spec/*.md spec/modules/*.md)
python3 tools/spec_snippets.py "$tmp/s" "${pages[@]}" > "$tmp/list" || fail "spec_snippets.py"
while IFS=$'\t' read -r f want where; do
    if [ "$want" = ok ]; then
        out=$("$fledge" check "$f" 2>&1) || fail "$where: $(echo "$out" | head -c 400)"
        continue
    fi
    # an example of spec/codes.md gives its code: compile codes and warnings from check, runtime codes when run
    case $want in
        FDG0009) out=$("$fledge" run "$f" 2>&1) ;; # check does not look for C code
        FDG21*) out=$("$fledge" lint "$f" 2>&1) ;; # only lint gives these
        FDG0023) out=$("$fledge" shader "$f" --target wgsl 2>&1) ;; # the target decides, not check
        FDG2112) out=$(FLEDGE_Z3=/nonexistent/z3 "$fledge" check "$f" 2>&1) ;; # as if z3 were missing
        FDG0033) if command -v "${FLEDGE_Z3:-z3}" >/dev/null; then out=$("$fledge" check "$f" 2>&1); else out='"code":"FDG0033"'; fi ;;
        FDG0*|FDG2*) out=$("$fledge" check "$f" 2>&1) ;;
        *) if grep -q '^test ' "$f"; then out=$("$fledge" test "$f" 2>&1); else out=$(cd "$tmp" && "$fledge" run "$f" 2>&1); fi ;;
    esac
    echo "$out" | grep -q "\"code\":\"$want\"" || fail "$where: should give $want: $(echo "$out" | head -c 400)"
done < "$tmp/list"
[ "$(wc -l < "$tmp/list")" -gt 60 ] || fail "too few code blocks found: $(wc -l < "$tmp/list")"

# 2. every code that src/ or std/ can give has an entry, and every entry is a code that exists
{
    grep -rhoE 'FDG[0-9]{4}' src std include | grep -v FDG0000
    # runtime errors made from a number: tn_panic(N, ...) and tn_fail(N, ...), case N: in tn_panic (N % 100)
    grep -hoE '(tn_fail|tn_panic)\([0-9]+' src/runtime.c std/*.c | grep -oE '[0-9]+$' | awk '{printf "FDG1%03d\n", $1 % 100}'
    sed -n '/void tn_panic(/,/^}/p' src/runtime.c | grep -oE 'case [0-9]+' | awk '{printf "FDG1%03d\n", $2 % 100}'
    echo FDG0000
} | sort -u > "$tmp/used"
grep -oE '^## FDG[0-9]{4}' spec/codes.md | cut -c4- | sort -u > "$tmp/documented"
missing=$(comm -23 "$tmp/used" "$tmp/documented" | tr '\n' ' ')
[ -z "$missing" ] || fail "codes without an entry in spec/codes.md: $missing"
extra=$(comm -13 "$tmp/used" "$tmp/documented" | tr '\n' ' ')
[ -z "$extra" ] || fail "entries in spec/codes.md of codes nothing gives: $extra"
# SPEC.md keeps one index line that points to the page
grep -q '`fledge spec codes`' SPEC.md || fail "SPEC.md does not point to fledge spec codes"
while read -r c; do
    out=$("$fledge" explain "$c") && echo "$out" | head -1 | grep -q "^## $c" || fail "fledge explain $c: $(echo "$out" | head -c 200)"
done < "$tmp/used"
out=$("$fledge" explain FDG0999); [ $? = 2 ] || fail "explain of an unknown code: $out"
[ "$("$fledge" spec fdg0005 | head -1 | cut -c1-10)" = "## FDG0005" ] || fail "spec fdg0005"

# 3. every page is reachable: topics, modules and the core
[ "$("$fledge" spec | head -1)" = "$(head -1 SPEC.md)" ] || fail "fledge spec"
for p in spec/*.md spec/modules/*.md; do
    n=$(basename "$p" .md)
    [ "$n" = README ] && continue
    "$fledge" spec "$n" | cmp -s - "$p" || fail "fledge spec $n does not print $p"
done
cmp -s COMPATIBILITY.md spec/compatibility.md || fail "COMPATIBILITY.md differs from spec/compatibility.md (keep them the same)"
grep -q "fledge spec compatibility" README.md || fail "README.md does not point to fledge spec compatibility"
out=$("$fledge" spec nosuch); [ $? = 2 ] && echo "$out" | grep -q 'stability' || fail "spec nosuch: $out"

# 4. every topic page and module page has a stability mark in spec/stability.md
for p in spec/*.md spec/modules/*.md; do
    n=$(basename "$p" .md)
    case $n in README | stability | codes) continue ;; esac
    grep -qE "^\| \`?$n\`? \|" spec/stability.md || fail "$n has no row in spec/stability.md"
done
python3 tests/stability.py || bad=1

[ $bad = 0 ] && echo "spec ok"
exit $bad
