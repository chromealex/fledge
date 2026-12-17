#!/bin/bash
# Errors of the standard modules regex, csv, url and html. Their tests are tests/ok/<name>_test.fdg.
# Usage: tests/std_text.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cd "$dir" || exit 1

# a call whose error main does not handle: runtime error FDG1018 with the message, in every mode
err() { # module, call, part of the message, exit code (101 by default)
    printf 'use %s\nfn main() {\n    let x = %s\n}\n' "$1" "$2" > bad.fdg
    out=$("$fledge" run bad.fdg 2>&1)
    code=$?
    [ $code = "${4:-101}" ] && echo "$out" | grep -qF "$3" || fail "$2: exit $code, $out"
    "$fledge" build --release bad.fdg -o bad > /dev/null 2>&1 || fail "$2: build"
    out=$(./bad 2>&1)
    code=$?
    [ $code = "${4:-101}" ] && echo "$out" | grep -qF "$3" || fail "$2: release exit $code, $out"
}
err url 'url.parse("example.com/x")?' 'url: no scheme'
err url 'url.parse("http://h:99999/")?' 'above 65535'
err url 'url.parse("http://h:8a/")?' 'is not a number'
err url 'url.parse("http://a b/")?' 'space or control character at byte 8'
err url 'url.resolve("x", "y")?' 'url: base: no scheme'
err url 'url.decode("%2")?' '% without two hex digits'
err url 'url.parse_query("a=%zz")?' '% without two hex digits'
err html 'html.render("{{{{a}}}}", {"b": "1"})?' 'no value for `a` in line 1'
err html 'html.render("\n{{{{a", {"a": "1"})?' '}} missing after {{ in line 2'
err html 'html.render("{{{{#a}}}}x", {"a": "1"})?' 'section `a` is not closed'
err html 'html.render("{{{{/a}}}}", {"a": "1"})?' '{{/a}} does not close'
err csv 'csv.parse("a\n\"b,c\nd")?' 'quote opened in line 2 is not closed'
err csv 'csv.parse("a\n\"b\"c")?' 'text after a closing quote in line 2'
# a pattern that is not valid is a mistake in the program: it stops
err regex 'regex.is_match(trim(" a(b"), "x")' 'regex: missing ) (at byte 3) in pattern `a(b`' 1
err regex 'regex.find_all(trim(" [z-a]"), "x")' 'range in a class goes backwards' 1
err regex 'regex.group(regex.find_all("(a)", "a")[0], "x")' 'no group `x`' 1
# fledge check finds invalid literal patterns (FDG0010) before the program runs
printf 'use regex as re\nfn main() {\n    print(re.replace("x{{2,1}}", "y", "z"))\n    print(re.is_match("ok+", "o"))\n}\n' > bad.fdg
out=$("$fledge" check bad.fdg)
echo "$out" | grep -qF '"code":"FDG0010","message":"not a valid pattern: {n,m} with m below n' && echo "$out" | grep -qF '"line":3,"col":22' \
    && [ "$(echo "$out" | grep -o FDG0010 | wc -l)" -eq 1 ] || fail "check of patterns: $out"
exit $bad
