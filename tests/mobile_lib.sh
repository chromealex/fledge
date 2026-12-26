#!/bin/bash
# Libraries for apps (experimental, spec/mobile.md): `--lib` with --target ios (an xcframework), android (.so per
# ABI with JNI functions) and wasm32-browser (a module whose exports JavaScript calls). A C host calls each library;
# it runs in the iOS simulator when FLEDGE_SIM names a booted one, with adb when FLEDGE_ADB=1 and a device or
# emulator is there, and
# in node for the browser. Prints SKIP for what this machine lacks.
# Usage: tests/mobile_lib.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
case "$(uname)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP mobile_lib: phones are built from macOS and Linux"; exit 0 ;; esac
fledge=${1:-target/release/fledge}
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }
n=0

cat >"$tmp/geo.fdg" <<'EOF'
enum Shape { Ball, Box }

@export fn add(a: int, b: int) -> int {
	return a + b
}

@export fn scale(xs: [f32], k: f32) {
	for i in 0..len(xs) {
		xs[i] = xs[i] * k
	}
}

@export fn greet(name: str) -> str {
	return $"hello, {name}"
}

@export fn sides(s: Shape) -> int {
	return match s {
		Ball => 0
		Box => 6
	}
}

@export fn total(xs: [long]) -> long {
	var t: long = 0
	for x in xs {
		t += x
	}
	return t
}

@export fn first(xs: [int]) -> int {
	return xs[0]
}
EOF
cat >"$tmp/host.c" <<'EOF'
#include <stdio.h>
#include "geo.h"
int main(void) {
	float xs[3] = { 1, 2, 3 };
	scale((fl_arr_f32){ xs, 3 }, 2.0f);
	int64_t ls[2] = { 40, 2 };
	printf("%d %g %g %s %d %lld\n", add(2, 3), xs[0], xs[2], greet(fl_cstr("phone")).ptr, sides(Shape_Box), (long long)total((fl_arr_long){ ls, 2 }));
	first((fl_arr_int){ 0, 0 });
	printf("error: %s\n", geo_error() ? "yes" : "no");
	return 0;
}
EOF
want=$'5 2 6 hello, phone 6 42\nerror: yes'

# ---- iOS: an xcframework of static libraries
if [ "$(uname)" = Darwin ] && xcrun --sdk iphonesimulator --show-sdk-path >/dev/null 2>&1; then
	out=$("$fledge" build --target ios --lib static "$tmp/geo.fdg" -o "$tmp/ios/geo.xcframework" 2>&1)
	[[ "$out" == *'"ok":true'* ]] || fail "ios xcframework: $(head -c 600 <<<"$out")"
	x=$tmp/ios/geo.xcframework
	plutil -p "$x/Info.plist" 2>/dev/null | grep -q '"ios-arm64"' || fail "xcframework has no ios-arm64: $(ls "$x")"
	plutil -p "$x/Info.plist" 2>/dev/null | grep -q 'ios-arm64_x86_64-simulator' || fail "xcframework has no fat simulator slice: $(ls "$x")"
	[ -f "$x/ios-arm64/Headers/geo.h" ] && [ -f "$x/ios-arm64/Headers/module.modulemap" ] || fail "xcframework headers: $(ls -R "$x" | head -20)"
	lipo -info "$x/ios-arm64_x86_64-simulator/libgeo.a" 2>/dev/null | grep -q "x86_64 arm64" || fail "simulator slice: $(lipo -info "$x/ios-arm64_x86_64-simulator/libgeo.a" 2>&1)"
	# only the exported names are global
	nm -gU "$x/ios-arm64/libgeo.a" 2>/dev/null | grep -q ' _tn_' && fail "runtime names are global in the iOS library"
	n=$((n + 1))
	# a host for the device links; one for the simulator runs there
	xcrun -sdk iphoneos clang -target arm64-apple-ios13.0 -I "$x/ios-arm64/Headers" "$tmp/host.c" "$x/ios-arm64/libgeo.a" -o "$tmp/host-ios" 2>"$tmp/err" || fail "ios host link: $(head -c 600 "$tmp/err")"
	arch=$([ "$(uname -m)" = arm64 ] && echo arm64 || echo x86_64)
	s=$x/ios-arm64_x86_64-simulator
	xcrun -sdk iphonesimulator clang -target $arch-apple-ios13.0-simulator -I "$s/Headers" "$tmp/host.c" "$s/libgeo.a" -o "$tmp/host-sim" 2>"$tmp/err" || fail "simulator host link: $(head -c 600 "$tmp/err")"
	if [ -n "$FLEDGE_SIM" ] && [ -x "$tmp/host-sim" ]; then
		got=$(xcrun simctl spawn "$FLEDGE_SIM" "$tmp/host-sim" 2>&1)
		[ "$got" = "$want" ] && echo "ran the iOS library in the simulator" || fail "ios library in the simulator: $got"
	fi
	[ -n "$FLEDGE_SIM" ] || echo "SKIP mobile_lib runs on iOS: no simulator given (FLEDGE_SIM)"
	# Swift: `import geo` through the module map
	printf 'import geo\nlet g = "swift".withCString { String(cString: greet(fl_cstr($0)).ptr) }\nprint(add(2, 3), g)\n' >"$tmp/main.swift"
	if xcrun -sdk iphonesimulator swiftc -target $arch-apple-ios13.0-simulator -I "$s/Headers" "$tmp/main.swift" "$s/libgeo.a" -o "$tmp/swift-sim" 2>"$tmp/err"; then
		if [ -n "$FLEDGE_SIM" ]; then
			got=$(xcrun simctl spawn "$FLEDGE_SIM" "$tmp/swift-sim" 2>&1)
			[ "$got" = "5 hello, swift" ] && echo "ran the iOS library from Swift in the simulator" || fail "swift in the simulator: $got"
		fi
	else
		fail "swift with import geo: $(head -c 600 "$tmp/err")"
	fi
	out=$("$fledge" build --target ios --lib shared "$tmp/geo.fdg" -o "$tmp/x" 2>&1)
	[[ "$out" == *static* ]] || fail "--lib shared for ios should say static: $out"
else
	echo "SKIP mobile_lib ios: no Xcode with the iOS SDK"
fi

# ---- Android: .so per ABI with JNI functions and the Java class
out=$("$fledge" build --target android --lib shared --jni com.example.Geo "$tmp/geo.fdg" -o "$tmp/android" 2>&1)
if [[ "$out" == *"no Android NDK found"* && -z "$ANDROID_NDK_HOME" ]]; then
	echo "SKIP mobile_lib android: no Android NDK (ANDROID_NDK_HOME)"
else
	[[ "$out" == *'"ok":true'* ]] || fail "android: $(head -c 600 <<<"$out")"
	a=$tmp/android
	for abi in arm64-v8a x86_64; do
		[ -f "$a/jniLibs/$abi/libgeo.so" ] || { fail "no $abi/libgeo.so: $(find "$a" | head)"; continue; }
		syms=$(nm -D --defined-only "$a/jniLibs/$abi/libgeo.so" 2>/dev/null || "$(dirname "$(command -v nm)")/nm" -D "$a/jniLibs/$abi/libgeo.so" 2>/dev/null)
		if [ -n "$syms" ]; then
			grep -q ' add$' <<<"$syms" || fail "$abi: add is not exported"
			grep -q 'Java_com_example_Geo_add$' <<<"$syms" || fail "$abi: no JNI function for add"
			grep -q ' tn_' <<<"$syms" && fail "$abi: runtime names are exported"
		fi
	done
	[ -f "$a/include/geo.h" ] || fail "no include/geo.h"
	j=$a/java/com/example/Geo.java
	[ -f "$j" ] || fail "no Geo.java: $(find "$a" | head)"
	grep -q 'public static native int add(int a, int b);' "$j" || fail "Geo.java: $(cat "$j")"
	grep -q 'public static native void scale(float\[\] xs, float k);' "$j" || fail "Geo.java scale: $(grep scale "$j")"
	grep -q 'public static native String greet(String name);' "$j" || fail "Geo.java greet"
	command -v javac >/dev/null || echo "SKIP mobile_lib Geo.java: no javac"
	command -v javac >/dev/null && { javac -d "$tmp/classes" "$j" 2>"$tmp/err" || fail "javac Geo.java: $(cat "$tmp/err")"; }
	n=$((n + 1))
	# a C host on the device, next to the library
	if [ -n "$FLEDGE_ADB" ] && command -v adb >/dev/null && [ "$(adb devices 2>/dev/null | grep -c 'device$')" -gt 0 ]; then
		abi=$(adb shell getprop ro.product.cpu.abi | tr -d '\r')
		t=$([ "$abi" = arm64-v8a ] && echo aarch64 || echo x86_64)-linux-android24
		ndk=${ANDROID_NDK_HOME:-${ANDROID_NDK_LATEST_HOME:-$(ls -d "${ANDROID_HOME:-$HOME/Library/Android/sdk}"/ndk/* 2>/dev/null | sort -V | tail -1)}}
		cc=$(ls -d "$ndk"/toolchains/llvm/prebuilt/*/bin/clang | head -1)
		"$cc" --target=$t -I "$a/include" "$tmp/host.c" -L "$a/jniLibs/$abi" -lgeo -o "$tmp/host-android" 2>"$tmp/err" || fail "android host: $(cat "$tmp/err")"
		adb push "$a/jniLibs/$abi/libgeo.so" "$tmp/host-android" /data/local/tmp/ >/dev/null 2>&1
		got=$(adb shell "cd /data/local/tmp && chmod 755 host-android && LD_LIBRARY_PATH=. ./host-android" 2>&1 | tr -d '\r')
		adb shell rm -f /data/local/tmp/libgeo.so /data/local/tmp/host-android >/dev/null 2>&1
		[ "$got" = "$want" ] && echo "ran the Android library on $abi" || fail "android library on $abi: $got"
	else
		echo "SKIP mobile_lib runs on Android: FLEDGE_ADB=1 is not set, or adb sees no device"
	fi
fi

# ---- the browser: a module whose exports JavaScript calls
out=$("$fledge" build --target wasm32-browser --lib shared "$tmp/geo.fdg" -o "$tmp/web/geo.wasm" 2>&1)
if [[ "$out" == *"no wasi-sdk found"* && -z "$WASI_SDK_PATH" ]]; then
	echo "SKIP mobile_lib web: no wasi-sdk"
else
	[[ "$out" == *'"ok":true'* ]] || fail "web: $(head -c 600 <<<"$out")"
	[ -f "$tmp/web/geo.mjs" ] || fail "no geo.mjs"
	n=$((n + 1))
	if command -v node >/dev/null && [ -f "$tmp/web/geo.mjs" ]; then
		cat >"$tmp/web/t.mjs" <<'EOF'
import { load } from "./geo.mjs";
const g = await load();
const xs = new Float32Array([1, 2, 3]);
g.scale(xs, 2);
console.log(`${g.add(2, 3)} ${xs[0]} ${xs[2]} ${g.greet("phone")} ${g.sides(1)} ${g.total(new BigInt64Array([40n, 2n]))}`);
g.first(new Int32Array(0));
console.log(`error: ${g.error() ? "yes" : "no"}`);
EOF
		got=$(cd "$tmp/web" && node t.mjs 2>&1)
		[ "$got" = "$want" ] && echo "ran the web library in node" || fail "web library in node: $got"
		# u64 above 2^63 has no sign, and a text may hold a zero byte
		printf '@export\nfn same(x: u64) -> u64 = x\n\n@export\nfn echo(s: str) -> str = s\n' >"$tmp/edge.fdg"
		"$fledge" build --target wasm32-browser --lib shared "$tmp/edge.fdg" -o "$tmp/web/edge.wasm" >"$tmp/out" 2>&1 || fail "web edge: $(head -c 600 "$tmp/out")"
		printf 'import { load } from "./edge.mjs";\nconst g = await load();\nconsole.log(`${g.same(18446744073709551615n)} ${g.same(5)} ${JSON.stringify([g.echo("a\\0bé"), g.echo("")])}`);\n' >"$tmp/web/edge_t.mjs"
		got=$(cd "$tmp/web" && node edge_t.mjs 2>&1)
		[ "$got" = '18446744073709551615 5 ["a\u0000bé",""]' ] || fail "web edge values: $got"
	elif [ -f "$tmp/web/geo.mjs" ]; then
		echo "SKIP mobile_lib web run: no node"
	fi
fi

[ $bad = 0 ] && echo "mobile_lib: $n libraries ok"
exit $bad
