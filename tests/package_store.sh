#!/bin/bash
# The store of packages in ~/.fledge (spec/packages.md): a package is flushed to the disk before it counts as there;
# several fledge processes fetch the same one at once; a process is killed half way, and what it left does not stay.
# Local repositories in a new temporary folder only.
# Usage: tests/package_store.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}
case $fledge in /* | ?:*) ;; *) fledge=$PWD/$fledge ;; esac
command -v git > /dev/null || { echo "SKIP package_store: no git"; exit 0; }
win=; case $(uname -s) in MINGW* | MSYS*) win=1; export MSYS2_ARG_CONV_EXCL='*' MSYS2_ENV_CONV_EXCL='*' ;; esac
dir=$(mktemp -d) && [ -d "$dir" ] || { echo "FAIL no temporary folder"; exit 1; }
trap 'rm -rf "${dir:?}"' EXIT
dir=$(cd "$dir" && pwd -P); [ -n "$win" ] && dir=$(cygpath -m "$dir")
export GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1 FLEDGE_HOME="$dir/home"
unset FLEDGE_INDEX FLEDGE_OFFLINE FLEDGE_TOKEN
printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
bad=0
fail() { echo "FAIL $*"; bad=1; }
# a package with many files, so that there is a middle to be killed in
mkdir -p "$dir/lib/data/more" "$dir/app" && cd "$dir/lib" || exit 1
git init -q; printf '[package]\nname = "lib"\nversion = "1.0.0"\n' > fledge.toml; printf 'fn v() -> int {\n\treturn 7\n}\n' > lib.fdg
for i in $(seq 300); do echo "file $i" > "data/f$i"; done; echo x > data/more/x
git add -A && git commit -qm one && git tag v1.0.0
cd "$dir/app" || exit 1
printf 'use lib\n\nfn main() {\n\tprint(lib.v())\n}\n' > main.fdg
"$fledge" add "$dir/lib" > "$dir/out" 2>&1 || fail "add: $(cat "$dir/out")"
store() { export FLEDGE_HOME="$dir/$1"; mkdir -p "$FLEDGE_HOME"; } # an empty store of this name
whole() { # $1: what came before; the package is there, and nothing half-made
    "$fledge" fetch > "$dir/out" 2>&1 || fail "$1: fetch: $(cat "$dir/out")"
    [ "$("$fledge" run main.fdg 2>&1 | tr -d '\r')" = 7 ] || fail "$1: run: $("$fledge" run main.fdg 2>&1)"
}
left() { ls -A "$FLEDGE_HOME/pkg" "$FLEDGE_HOME/git" 2> /dev/null | grep -E '^\.fledge-|\.tmp'; }

# 1. the order of the calls to the system: every file is flushed before the folder gets its name
if [ -n "$win" ]; then
    echo "SKIP package_store: the order of flushing, which is watched with a preloaded library"
else
    cat > "$dir/watch.c" <<'END'
#define _GNU_SOURCE
#include <fcntl.h>
#include <limits.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
// only fledge is watched, not the git that it starts
__attribute__((constructor)) static void alone(void) { unsetenv("LD_PRELOAD"); unsetenv("DYLD_INSERT_LIBRARIES"); }
static void note(const char *what, const char *path) {
    char b[PATH_MAX + 32];
    int n = snprintf(b, sizeof b, "%s %s\n", what, path), f = open(getenv("WATCH_LOG"), O_WRONLY | O_APPEND | O_CREAT, 0600);
    if (write(f, b, n) != n) _exit(99);
    close(f);
}
#ifdef __APPLE__
static void name(int fd, char *p) { if (fcntl(fd, F_GETPATH, p)) strcpy(p, "?"); }
static int my_fsync(int fd) { char p[PATH_MAX]; int r = fsync(fd); name(fd, p); note("flush", p); return r; }
static int my_rename(const char *a, const char *b) { note("rename", b); return rename(a, b); }
static int my_fcntl(int fd, int cmd, ...) {
    va_list l; va_start(l, cmd); void *x = va_arg(l, void *); va_end(l);
    int r = fcntl(fd, cmd, x);
    if (cmd == F_FULLFSYNC) { char p[PATH_MAX]; name(fd, p); note("full", p); }
    return r;
}
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *a, *b; } swap[] = {{my_fsync, fsync}, {my_rename, rename}, {my_fcntl, fcntl}};
#else
#include <dlfcn.h>
static void name(int fd, char *p) { char s[64]; snprintf(s, sizeof s, "/proc/self/fd/%d", fd); ssize_t n = readlink(s, p, PATH_MAX - 1); p[n < 0 ? 0 : n] = 0; }
int fsync(int fd) { char p[PATH_MAX]; int r = ((int (*)(int))dlsym(RTLD_NEXT, "fsync"))(fd); name(fd, p); note("flush", p); return r; }
int rename(const char *a, const char *b) { note("rename", b); return ((int (*)(const char *, const char *))dlsym(RTLD_NEXT, "rename"))(a, b); }
#endif
END
    store watched; : > "$dir/calls"
    if cc -shared -fPIC -o "$dir/watch.so" "$dir/watch.c" -ldl 2> "$dir/err" || cc -dynamiclib -o "$dir/watch.so" "$dir/watch.c" 2> "$dir/err"; then
        WATCH_LOG="$dir/calls" LD_PRELOAD="$dir/watch.so" DYLD_INSERT_LIBRARIES="$dir/watch.so" "$fledge" fetch > "$dir/out" 2>&1 || fail "fetch, watched: $(cat "$dir/out")"
        python3 - "$dir/calls" "$FLEDGE_HOME/pkg" "$(uname -s)" > "$dir/out" 2>&1 <<'END' || fail "order of flushing: $(cat "$dir/out")"
import os, sys
log = [l.rstrip("\n").split(" ", 1) for l in open(sys.argv[1])]
pkg = sys.argv[2]
at = [i for i, (w, p) in enumerate(log) if w == "rename" and os.path.dirname(p) == pkg]
assert len(at) == 1, f"{len(at)} folders got a name in the store; {len(log)} calls seen"
done = {p.split("/.fledge-stage-", 1)[1].partition("/")[2] for w, p in log[:at[0]] if w != "rename" and "/.fledge-stage-" in p}
top = log[at[0]][1]
need = {""}
for d, _, files in os.walk(top):
    need |= {os.path.relpath(os.path.join(d, f), top) for f in files} | ({os.path.relpath(d, top)} if d != top else set())
assert len(need) > 300 and ".fledge-ok" in need, "the package is not whole"
assert not need - done, f"not flushed before: {sorted(need - done)[:5]}"
if sys.argv[3] == "Darwin":
    assert any(w == "full" and "/.fledge-stage-" in p for w, p in log[:at[0]]), "the disk was not told to write everything"
assert any(w != "rename" and p == pkg for w, p in log[at[0]:]), "the new name itself was not flushed"
END
    else
        echo "SKIP package_store: the order of flushing: no library could be built: $(head -2 "$dir/err")"
    fi
fi

# 2. eight at once: one package, an empty store
store many
for i in 1 2 3 4 5 6 7 8; do cp -R "$dir/app" "$dir/app$i"; done
for i in 1 2 3 4 5 6 7 8; do (cd "$dir/app$i" && "$fledge" fetch > out 2>&1 || cat out > "$dir/bad$i") & done; wait
cat "$dir"/bad? > "$dir/out" 2> /dev/null; [ -s "$dir/out" ] && fail "eight at once: $(cat "$dir/out")"
[ -z "$(left)" ] || fail "eight at once left: $(left)"
whole "after eight at once"

# 3. killed at many moments, always in the same store; it is emptied now and then, so that all steps come up
store killed; hit=0
for i in $(seq 40); do
    [ $((i % 8)) = 1 ] && { mv "$FLEDGE_HOME" "$dir/away$i"; mkdir "$FLEDGE_HOME"; }
    [ $((i % 4)) = 3 ] && [ -d "$FLEDGE_HOME/pkg" ] && mv "$FLEDGE_HOME/pkg" "$dir/gone$i"
    "$fledge" fetch > "$dir/out" 2>&1 & p=$!
    sleep "0.$(printf %03d $((i * 7)))"
    kill -9 $p 2> /dev/null && hit=$((hit + 1)); wait $p 2> /dev/null
    if [ $((i % 5)) = 0 ]; then whole "after kill $i"; fi
done
whole "after $hit kills"
[ $hit -ge 5 ] || fail "only $hit of 40 fetches were still running when they were killed: the test tests nothing"
# what such a process leaves goes away after an hour, not before; so does nothing else
m=$(ls -d "$FLEDGE_HOME"/git/*[0-9a-f] | head -1)
for f in "$FLEDGE_HOME/pkg/.fledge-stage-1-0" "$FLEDGE_HOME/pkg/.fledge-old-x-1-0" "$m.tmp1"; do mkdir -p "$f.new" "$f"; echo x > "$f/file"; touch -t 202001010000 "$f"; done
mkdir -p "$FLEDGE_HOME/pkg/other"; touch -t 202001010000 "$FLEDGE_HOME/pkg/other"
again() { mv "$(ls -d "$FLEDGE_HOME"/pkg/*[0-9a-f] | grep -E '/[0-9a-f]{32}$')" "$dir/again$1"; "$fledge" fetch > "$dir/out" 2>&1 || fail "fetch $1: $(cat "$dir/out")"; }
# another process is at the store: nothing of it is touched
cat > "$dir/hold.py" <<'END'
import os, sys, time
f = open(sys.argv[1], "r+")
if os.name == "nt":
    import ctypes, msvcrt
    k = ctypes.WinDLL("kernel32")
    k.LockFileEx.argtypes = [ctypes.c_void_p] + [ctypes.c_uint32] * 4 + [ctypes.c_void_p]
    assert k.LockFileEx(msvcrt.get_osfhandle(f.fileno()), 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, ctypes.create_string_buffer(32))  # shared
else:
    import fcntl
    fcntl.flock(f, fcntl.LOCK_SH)
open(sys.argv[2], "w").close()
time.sleep(60)
END
python3 "$dir/hold.py" "$FLEDGE_HOME/pkg/.lock" "$dir/held" & p=$!
for _ in $(seq 100); do [ -e "$dir/held" ] && break; sleep 0.1; done; [ -e "$dir/held" ] || fail "cannot hold the lock"
again held; [ -e "$FLEDGE_HOME/pkg/.fledge-stage-1-0/file" ] && [ -e "$FLEDGE_HOME/pkg/.fledge-old-x-1-0/file" ] || fail "cleaned up although another process holds the store"
kill $p; wait $p 2> /dev/null
again free
for f in "$FLEDGE_HOME/pkg/.fledge-stage-1-0" "$FLEDGE_HOME/pkg/.fledge-old-x-1-0" "$m.tmp1"; do
    [ ! -e "$f" ] || fail "still there after an hour: $f"; [ -d "$f.new" ] || fail "too early: $f.new"
done
[ -d "$FLEDGE_HOME/pkg/other" ] || fail "cleaned up what is not fledge's"

# 4. lock files of a killed git do not stop the next fetch
(cd "$dir/lib" && git commit -q --allow-empty -m two && git tag v1.0.1)
for f in refs/heads/main.lock packed-refs.lock config.lock HEAD.lock; do : > "$m/$f"; done
"$fledge" update > "$dir/out" 2>&1 || fail "update after a killed git: $(cat "$dir/out")"
grep -q '1.0.1' "$dir/out" || fail "update did not see the new version: $(cat "$dir/out")"
[ $bad = 0 ] && echo "package store: all passed ($hit kills)"
exit $bad
