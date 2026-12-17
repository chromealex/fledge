#!/bin/bash
# Tests of the standard modules regex, csv, url and html (tests/std/<name>_test.fdg): fledge test, the same tests
# through both builds, and their errors.
# Usage: tests/std_text.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
mods="csv html url"
# until `use NAME` finds the standard modules by itself, they stand next to the tests
for m in $mods; do cp "$here/../std/$m.fdg" "$here/std/${m}_test.fdg" "$dir"; done
cd "$dir" || exit 1
for m in $mods; do
    n=${m}_test
    out=$("$fledge" test "$n.fdg") || fail "test $n: $out"
    python3 "$here/../tools/tests_to_main.py" "$n.fdg" all.fdg
    grep -q '^fn main' all.fdg || { echo 'fn main() {' >> all.fdg; grep -o '^fn t[0-9]*' all.fdg | sed 's/^fn \(.*\)/    \1()?/' >> all.fdg; echo '}' >> all.fdg; }
    "$fledge" run all.fdg > run.txt 2>&1 || fail "run $n: $(cat run.txt)"
    for mode in "" --release; do
        "$fledge" build $mode all.fdg -o all > log 2>&1 && ./all > out.txt 2>&1 || fail "build $mode $n: $(head -c 600 log out.txt)"
        cmp -s run.txt out.txt || fail "build $mode $n: output differs from run"
    done
done

# errors: for now they stop the program with exit code 1 and a message (until T! exists)
err() { # module, call, part of the message
    printf 'use %s\nfn main() {\n    let x = %s\n}\n' "$1" "$2" > bad.fdg
    out=$("$fledge" run bad.fdg 2>&1)
    code=$?
    [ $code = 1 ] && echo "$out" | grep -qF "$3" || fail "$2: exit $code, $out"
}
err url 'url.parse("example.com/x")' 'url: no scheme'
err url 'url.parse("http://h:99999/")' 'above 65535'
err url 'url.parse("http://h:8a/")' 'is not a number'
err url 'url.parse("http://a b/")' 'space or control character at byte 8'
err url 'url.decode("%2")' '% without two hex digits'
err url 'url.parse_query("a=%zz")' '% without two hex digits'
err html 'html.render("{{a}}", {"b": "1"})' 'no value for `a` in line 1'
err html 'html.render("\n{{a", {"a": "1"})' '}} missing after {{ in line 2'
err html 'html.render("{{#a}}x", {"a": "1"})' 'section `a` is not closed'
err html 'html.render("{{/a}}", {"a": "1"})' '{{/a}} does not close'
err csv 'csv.parse("a\n\"b,c\nd")' 'quote opened in line 2 is not closed'
err csv 'csv.parse("a\n\"b\"c")' 'text after a closing quote in line 2'
exit $bad
