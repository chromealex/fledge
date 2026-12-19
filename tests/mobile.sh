#!/bin/bash
# Builds for phones (experimental, spec/mobile.md): files of tests/ok built with --target for iOS (device and
# simulator, with Xcode) and Android (arm64 and x86_64, with the NDK); each must give a program of that kind.
# They also run, with the output of `fledge run`: in an iOS simulator when FLEDGE_SIM names a booted one (a UDID,
# or "booted"), and on Android when FLEDGE_ADB=1 and `adb` sees a device or emulator. Prints SKIP for what this machine lacks.
# Usage: tests/mobile.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
case "$(uname)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP mobile: phones are built from macOS and Linux"; exit 0 ;; esac
fledge=${1:-target/release/fledge}
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }
printf 'fn main() {\n\tprint("hi")\n}\n' >"$tmp/hi.fdg"

targets=
if [ "$(uname)" != Darwin ]; then
	echo "SKIP mobile ios: macOS only"
elif xcrun --sdk iphonesimulator --show-sdk-path >/dev/null 2>&1; then
	targets="aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios-sim"
else
	echo "SKIP mobile ios: no Xcode with the iOS SDK"
fi
if "$fledge" build --target aarch64-linux-android "$tmp/hi.fdg" -o "$tmp/hi" 2>&1 | grep -q "no Android NDK found" && [ -z "$ANDROID_NDK_HOME" ]; then
	echo "SKIP mobile android: no Android NDK (ANDROID_NDK_HOME)"
else
	targets="$targets aarch64-linux-android x86_64-linux-android"
fi
[ -z "$targets" ] && exit 0

# what `file` says about a program of each target
kind() {
	case $1 in
	aarch64-apple-ios*) echo "Mach-O 64-bit executable arm64" ;;
	x86_64-apple-ios*) echo "Mach-O 64-bit executable x86_64" ;;
	aarch64-linux-android) echo "ARM aarch64" ;;
	x86_64-linux-android) echo "x86-64" ;;
	esac
}
# a platform of the Mach-O header: 2 iOS, 7 iOS simulator
platform() { otool -l "$1" 2>/dev/null | awk '/LC_BUILD_VERSION/ {f=1} f && /platform/ {print $2; exit}'; }

# A mix of the language and of standard modules.
files="basics arrays enums lambdas generics strings maps errors optional std_json std_random regex_test std_time std_fs csv_test parallel channels"
adb_ok=
[ -n "$FLEDGE_ADB" ] && command -v adb >/dev/null && [ "$(adb devices 2>/dev/null | grep -c 'device$')" -gt 0 ] && adb_ok=1
# only building (no simulator, no device): fewer files
[ -z "$FLEDGE_SIM" ] && [ -z "$adb_ok" ] && files="basics std_json std_random parallel channels"
[ -n "$FLEDGE_SIM" ] || echo "SKIP mobile runs on iOS: no simulator given (FLEDGE_SIM)"
[ -n "$adb_ok" ] || echo "SKIP mobile runs on Android: FLEDGE_ADB=1 is not set, or adb sees no device"
abi=
[ -n "$adb_ok" ] && abi=$(adb shell getprop ro.product.cpu.abi | tr -d '\r')
n=0
for name in $files; do
	f=tests/ok/$name.fdg
	[ -f "$f" ] || continue
	python3 tools/tests_to_main.py "$f" "$tmp/$name.fdg"
	"$fledge" run "$tmp/$name.fdg" >"$tmp/want" 2>&1
	for t in $targets; do
		out=$("$fledge" build --target "$t" "$tmp/$name.fdg" -o "$tmp/$name-$t" 2>&1)
		[[ "$out" == *'"ok":true'* ]] || { fail "$name $t: $(head -c 400 <<<"$out")"; continue; }
		file "$tmp/$name-$t" | grep -q "$(kind "$t")" || fail "$name $t: $(file "$tmp/$name-$t")"
		case $t in
		aarch64-apple-ios) [ "$(platform "$tmp/$name-$t")" = 2 ] || fail "$name $t: not an iOS program" ;;
		*-apple-ios-sim) [ "$(platform "$tmp/$name-$t")" = 7 ] || fail "$name $t: not an iOS simulator program" ;;
		esac
		n=$((n + 1))
		# run where this machine can
		got=
		if [ -n "$FLEDGE_SIM" ] && [ "$t" = "$( [ "$(uname -m)" = arm64 ] && echo aarch64 || echo x86_64)-apple-ios-sim" ]; then
			got=$(cd "$tmp" && xcrun simctl spawn "$FLEDGE_SIM" "./$name-$t" 2>&1)
		elif [ -n "$adb_ok" ] && grep -q '"/tmp/' "$f"; then
			continue # Android has no /tmp
		elif [ -n "$adb_ok" ] && { [ "$abi" = arm64-v8a ] && [ "$t" = aarch64-linux-android ] || [ "$abi" = x86_64 ] && [ "$t" = x86_64-linux-android ]; }; then
			adb push "$tmp/$name-$t" /data/local/tmp/fledge-test >/dev/null 2>&1
			got=$(adb shell "cd /data/local/tmp && chmod 755 fledge-test && ./fledge-test" 2>&1 | tr -d '\r')
		else
			continue
		fi
		[ "$got" = "$(cat "$tmp/want")" ] || fail "$name $t ran: $(diff <(echo "$got") "$tmp/want" | head -10)"
		echo "ran $name on $t"
	done
done

# what phones lack
printf 'use image\n\nfn main() {\n\tprint("x")\n}\n' >"$tmp/img.fdg"
for t in $targets; do
	out=$("$fledge" build --target "$t" "$tmp/img.fdg" -o "$tmp/img" 2>&1)
	[[ "$out" == *FDG0017* && "$out" == *"use image"* ]] || fail "use image on $t: expected FDG0017, got: $(head -c 300 <<<"$out")"
done
if [[ "$targets" == *android* ]]; then
	printf 'use process\n\nfn main() {\n\tprint("x")\n}\n' >"$tmp/pr.fdg"
	out=$("$fledge" build --target aarch64-linux-android "$tmp/pr.fdg" -o "$tmp/pr" 2>&1)
	[[ "$out" == *FDG0017* && "$out" == *android28* ]] || fail "use process on API 24: $(head -c 300 <<<"$out")"
	out=$("$fledge" build --target aarch64-linux-android28 "$tmp/pr.fdg" -o "$tmp/pr" 2>&1)
	[[ "$out" == *'"ok":true'* ]] || fail "use process on API 28: $(head -c 300 <<<"$out")"
fi
out=$("$fledge" build --target ios "$tmp/hi.fdg" -o "$tmp/x" 2>&1)
[[ "$out" == *"3 targets"* ]] || fail "--target ios for a program: $out"
out=$("$fledge" build --target riscv-phone "$tmp/hi.fdg" 2>&1)
[[ "$out" == *"no build target"* ]] || fail "unknown target: $out"

[ -n "$adb_ok" ] && adb shell rm -f /data/local/tmp/fledge-test >/dev/null 2>&1
[ $bad = 0 ] && echo "mobile: $n builds ok ($targets)"
exit $bad
