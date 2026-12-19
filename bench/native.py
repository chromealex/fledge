"""On an ARM64 Mac, stops a benchmark that would run a language as x86-64 code (Rosetta), about half as fast: with
an old /usr/local in front of /opt/homebrew in PATH, `ruby` is such a program."""
import os, platform, shutil, subprocess, sys

SEEN = set()


LANGUAGES = {"ruby", "python3", "pypy3", "php", "node", "bun", "lua", "luajit"}


def check_all(cmd):
    """the same for a command that starts the language through a shell"""
    check(cmd)
    for w in cmd:
        if w in LANGUAGES:
            check([w])


def check(cmd):
    """cmd: the command of a program to measure, as a list"""
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        return
    path = os.path.realpath(shutil.which(cmd[0]) or cmd[0])
    if path in SEEN:
        return
    SEEN.add(path)
    r = subprocess.run(["lipo", "-archs", path], capture_output=True, text=True)
    if r.returncode == 0 and "arm64" not in r.stdout:
        sys.exit(f"{path} is an x86-64 program, so its times would be those of Rosetta; put the ARM64 one first in PATH")


def tools(more=()):
    """path, processor and version of every tool of the tables, as Markdown; stops when one is an x86-64 program on an ARM64
    Mac, or (more: names that may be missing) is not there"""
    import langs
    rust = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True).stdout.strip()
    brew = "/opt/homebrew/opt"
    # name: (program, argument that prints the version)
    all_ = {"rustc": (os.path.join(rust, "bin", "rustc"), "--version"), "cargo": (os.path.join(rust, "bin", "cargo"), "--version"), "clang": ("clang", "--version"),
            "clang++": ("clang++", "--version"), "go": ("go", "version"), "zig": ("zig", "version"), "swiftc": ("swiftc", "--version"), "dotnet": ("dotnet", "--version"),
            "java": (langs.JAVA, "--version"), "java (bench/parallel)": (f"{brew}/openjdk@27/bin/java", "--version"), "java (bench/public)": (f"{brew}/openjdk/bin/java", "--version"),
            "kotlinc": ("kotlinc", "-version"), "node": ("node", "--version"), "bun": ("bun", "--version"), "python3": ("python3", "--version"), "this Python": (sys.executable, "--version"),
            "pypy3": ("pypy3", "--version"), "php": ("php", "--version"), "ruby": ("ruby", "--version"), "lua": ("lua", "-v"), "luajit": ("luajit", "-v"), "wrk": ("wrk", "-v")}
    mac, bad = platform.system() == "Darwin" and platform.machine() == "arm64", []
    print("| tool | path | processor | version |\n|---|---|---|---|")
    for name, (cmd, arg) in all_.items():
        path = shutil.which(cmd)
        if not path:
            print(f"| {name} | missing | | |")
            if name not in more:
                bad.append(f"{name} is missing")
            continue
        path = os.path.realpath(path)
        r = subprocess.run(["lipo", "-archs", path], capture_output=True, text=True) if mac else None
        arch = platform.machine() if r is None else " ".join(r.stdout.split()) if r.returncode == 0 else "script"
        if mac and r.returncode == 0 and "arm64" not in r.stdout:
            bad.append(f"{path} is an x86-64 program")
        r = subprocess.run([cmd, arg], capture_output=True, text=True, stdin=subprocess.DEVNULL)
        lines = [l.strip() for l in (r.stdout + "\n" + r.stderr).split("\n") if any(c.isdigit() for c in l)]
        print(f"| {name} | {path} | {arch} | {lines[0][:90] if lines else '?'} |")
    if bad:
        sys.exit("tools: " + "; ".join(bad) + " (put the right one first in PATH)")


if __name__ == "__main__":
    tools(sys.argv[1:])
