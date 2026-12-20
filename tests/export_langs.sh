#!/bin/bash
# The C interface of `fledge build --lib` from C++, Rust, Swift and C#: every host in tests/export/langs makes the same
# calls of geo.fdg (numbers, texts, a struct, an array in place, an error of `fail`, a runtime error, a callback, a function
# value, keeping and freeing) and prints want.txt. Where a compiler is missing, a SKIP line says so.
# C# builds without package sources, so nothing is downloaded.
# Usage: tests/export_langs.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
skip() { echo "SKIP $1: $2"; }
win=; lib=libgeo.so
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1; lib=geo.dll ;; Darwin) lib=libgeo.dylib ;; esac
src=$here/export/langs
mkdir -p "$dir/lib" "$dir/cs" "$dir/mod"
# Build the independent client object before Fledge emits its header. Only the link step sees the library.
cxx=$(command -v c++ || command -v g++ || command -v clang++)
if [ -n "$cxx" ]; then
    "$cxx" -std=c++11 -O1 -Wall -Wextra -I"$src/abi-v1" -c "$src/host.cpp" -o "$dir/client.o" > "$dir/log" 2>&1 ||
        { fail "C++ ABI client does not compile: $(head -c 1500 "$dir/log")"; exit 1; }
fi
"$fledge" build --release --lib shared "$here/export/geo.fdg" -o "$dir/lib/$lib" > "$dir/log" 2>&1 || { fail "build --lib shared: $(head -c 800 "$dir/log")"; exit 1; }

# runs a host; evens() makes 400 MB, so a host that stays below 250 MB shows that geo_thread_end frees
check() { # name, command...
    local name=$1; shift
    python3 - "$dir/out" "$@" > "$dir/log" 2>&1 <<'PY'
import subprocess, sys
with open(sys.argv[1], "wb") as out:
    s = subprocess.run(sys.argv[2:], stdout=out, stderr=subprocess.STDOUT).returncode
try:
    import resource
    mb = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)
except ImportError:  # Windows
    mb = 0
if mb > 250:
    print(f"{mb:.0f} MB: geo_thread_end does not free")
sys.exit(s or mb > 250)
PY
    local st=$?
    tr -d '\r' < "$dir/out" > "$dir/lf"
    cmp -s "$dir/lf" "$src/want.txt" || { fail "$name: output differs (exit $st): $(diff "$src/want.txt" "$dir/lf" | head -8 | tr '\n' '|')"; return; }
    [ $st = 0 ] && echo "$name ok" || fail "$name: exit $st: $(cat "$dir/log")"
}

rpath="-Wl,-rpath,$dir/lib"; [ -n "$win" ] && { rpath=; export PATH="$dir/lib:$PATH"; }
if [ -z "$cxx" ]; then skip C++ "no compiler"
elif "$cxx" -std=c++11 -O1 -Wall -Wextra -I"$dir/lib" "$src/host.cpp" -L"$dir/lib" -lgeo $rpath -o "$dir/hostpp" > "$dir/log" 2>&1; then check C++ "$dir/hostpp"
else fail "C++ host does not build: $(head -c 1500 "$dir/log")"; fi

if [ -n "$cxx" ]; then
    if "$cxx" "$dir/client.o" -L"$dir/lib" -lgeo $rpath -o "$dir/client" > "$dir/log" 2>&1; then
        check "C++ 1.0 ABI" "$dir/client"
    else
        fail "C++ ABI client does not link: $(head -c 1500 "$dir/log")"
    fi
fi

# errors.c: many runtime errors; on Windows also in a process with Control Flow Guard, which refuses the longjmp of the C library
printf 'in a row: 1000\nrounding up: 1000 1\nthreads: 8000\ncallback: 21 2\n' > "$dir/want_errors"
errors() { # name, program
    "$2" 2> "$dir/log" | tr -d '\r' > "$dir/lf"; local st=${PIPESTATUS[0]}
    [ "$st" = 0 ] && cmp -s "$dir/lf" "$dir/want_errors" && echo "$1 ok $(tr -d '\r' < "$dir/log")" || fail "$1: exit $st: $(tr '\n' '|' < "$dir/lf") $(head -c 400 "$dir/log")"
}
cc=$(command -v cc || command -v gcc || command -v clang)
if [ -z "$cc" ]; then skip errors.c "no compiler"
elif "$cc" -O2 -Wall "$src/../errors.c" -L"$dir/lib" -lgeo $rpath -lm -lpthread -o "$dir/errors" > "$dir/log" 2>&1; then errors errors.c "$dir/errors"
else fail "errors.c does not build: $(head -c 1500 "$dir/log")"; fi
if [ -n "$win" ]; then
    arch=x86_64; cet=-Wl,-cetcompat
    if gcc -dumpmachine | grep -q '^aarch64-'; then arch=aarch64; cet=; fi
    clang="/c/Program Files/LLVM/bin/clang.exe" # finds the linker and the libraries of Visual Studio by itself
    if [ ! -x "$clang" ]; then skip "errors.c with Control Flow Guard" "no LLVM for Visual Studio"
    elif "$clang" --target="$arch-pc-windows-msvc" -O2 -Xclang -cfguard "$(cygpath -m "$src/../errors.c")" "$(cygpath -m "$dir/lib/libgeo.dll.a")" \
        -Wl,-guard:cf $cet -o "$(cygpath -m "$dir/errors_cfg.exe")" > "$dir/log" 2>&1; then
        errors "errors.c with Control Flow Guard" "$dir/errors_cfg.exe"
        grep -q "Guard on" "$dir/log" || fail "errors.c: Control Flow Guard is not on"
    else fail "errors.c with Control Flow Guard does not build: $(head -c 1500 "$dir/log")"; fi
fi

if ! command -v rustc > /dev/null; then skip Rust "no rustc"
elif [ -n "$win" ] && rustc -vV | grep -q '^host: .*msvc'; then skip Rust "this rustc links with MSVC, the library is of MinGW"
elif rustc --edition 2021 -O -D warnings "$src/host.rs" -L "native=$dir/lib" -l dylib=geo ${rpath:+-C link-arg=$rpath} -o "$dir/hostrs" > "$dir/log" 2>&1; then check Rust "$dir/hostrs"
else fail "Rust host does not build: $(head -c 1500 "$dir/log")"; fi

if ! command -v swiftc > /dev/null; then skip Swift "no swiftc"
elif [ -n "$win" ]; then skip Swift "Swift on Windows links with MSVC, the library is of MinGW"
else
    cp "$dir/lib/geo.h" "$dir/mod/"
    printf 'module Geo {\n\theader "geo.h"\n\tlink "geo"\n\texport *\n}\n' > "$dir/mod/module.modulemap"
    if swiftc -O -I "$dir/mod" -module-cache-path "$dir/cache" "$src/host.swift" -L "$dir/lib" -lgeo -Xlinker -rpath -Xlinker "$dir/lib" -o "$dir/hostsw" > "$dir/log" 2>&1; then check Swift "$dir/hostsw"
    else fail "Swift host does not build: $(head -c 1500 "$dir/log")"; fi
fi

if ! command -v dotnet > /dev/null || ! sdk=$(dotnet --version 2> /dev/null); then skip C# "no .NET SDK"
else
    export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_SKIP_FIRST_TIME_EXPERIENCE=1
    cp "$src/Host.cs" "$dir/cs/"
    echo '<configuration><packageSources><clear /></packageSources></configuration>' > "$dir/cs/nuget.config"
    cat > "$dir/cs/Host.csproj" <<XML
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net${sdk%%.*}.0</TargetFramework>
    <AllowUnsafeBlocks>true</AllowUnsafeBlocks>
    <UseAppHost>false</UseAppHost>
    <TreatWarningsAsErrors>true</TreatWarningsAsErrors>
  </PropertyGroup>
</Project>
XML
    if (cd "$dir/cs" && dotnet build -c Release -o out --nologo -v q --disable-build-servers) > "$dir/log" 2>&1; then
        cp "$dir/lib/"*geo.* "$dir/cs/out/" # P/Invoke looks next to the program
        check C# dotnet "$dir/cs/out/Host.dll"
    else fail "C# host does not build: $(head -c 1500 "$dir/log")"; fi
fi
exit $bad
