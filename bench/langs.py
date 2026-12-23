#!/usr/bin/env python3
"""Builds the same benchmark program in the other major compiled languages: C#, Java, Kotlin, Go, Swift, Zig.

Shared by bench/run.py, bench/flagship and bench/modules/*/bench.py, so every table builds them the same way.

    import langs
    b = langs.build("Go", "bench/fib/fib.go", out_dir)     # a file, or a folder for programs of several files
    b.cmd, b.size, b.seconds                                 # command that runs it, size in bytes, build time
    langs.available()                                        # the columns whose toolchain is installed

Columns (langs.COLS) and how they are built:
- C#: .NET 10, `dotnet publish -c Release` (JIT, framework-dependent: size is the app's .dll files without .NET).
- C# AOT: the same with NativeAOT (`-p:PublishAot=true`): one native file.
- Java: OpenJDK 25 (LTS), javac then `java -cp app.jar Main`; size is the .jar without the JVM.
- Kotlin: Kotlin 2.5 on the same JVM, `kotlinc -include-runtime` (size includes the Kotlin library).
- Go: `go build` (optimised by default).
- Swift: Swift 6.2, `swiftc -O` (keeps bounds and overflow checks, like Fledge; -Ounchecked is not used).
- Zig: Zig 0.17, `-O ReleaseSafe` (bounds and overflow checks, like Fledge); "Zig fast" is ReleaseFast (no checks).
Every timing includes the whole process: JVM and .NET start-up and JIT warm-up are part of the time.
Single files: bench/NAME/NAME.cs .java .kt .go .swift .zig; Java's main class is Main, Kotlin's NAMEKt.
Folders: C# with a .csproj, Java/Kotlin with Main / main(), Go with go.mod, Swift with main.swift (or
Package.swift), Zig with main.zig. Java and Kotlin libraries are .jar files from Maven Central kept in JARS
(bench/langs_jars.sh fetches them); they are named in a file `deps` next to the sources, one per line.
"""
import glob, os, re, shutil, subprocess, time

import builds

HERE = os.path.dirname(os.path.abspath(__file__))
COLS = ["C#", "C# AOT", "Java", "Kotlin", "Go", "Swift", "Zig"]
JAVA_HOME = os.environ.get("JAVA_HOME_25", "/opt/homebrew/opt/openjdk@25")
JAVA = os.path.join(JAVA_HOME, "bin", "java")
JARS = os.environ.get("FLEDGE_BENCH_JARS", os.path.expanduser("~/.cache/fledge-bench/jars"))
EXT = {"C#": "cs", "C# AOT": "cs", "Java": "java", "Kotlin": "kt", "Go": "go", "Swift": "swift", "Zig": "zig", "Zig fast": "zig"}
TOOL = {"C#": "dotnet", "C# AOT": "dotnet", "Java": os.path.join(JAVA_HOME, "bin", "javac"), "Kotlin": "kotlinc",
        "Go": "go", "Swift": "swiftc", "Zig": "zig", "Zig fast": "zig"}
ENV = {**os.environ, "JAVA_HOME": JAVA_HOME, "DOTNET_CLI_TELEMETRY_OPTOUT": "1", "DOTNET_NOLOGO": "1",
       "DOTNET_SKIP_FIRST_TIME_EXPERIENCE": "1", "GOTOOLCHAIN": "local"}
for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
    ENV.pop(k, None)


class Built:
    def __init__(self, cmd, size, seconds, path):
        self.cmd, self.size, self.seconds, self.path = cmd, size, seconds, path


def available(cols=COLS):
    return [c for c in cols if shutil.which(TOOL[c]) or os.path.exists(TOOL[c])]


def source(lang, base):
    """bench/fib/fib + C# -> bench/fib/fib.cs if it exists; a folder is returned as it is"""
    if os.path.isdir(base):
        return base
    p = f"{base}.{EXT[lang]}"
    return p if os.path.exists(p) else None


def sh(cmd, cwd=None):
    r = builds.run(cmd, cwd=cwd, env=ENV, capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(f"{' '.join(cmd)}\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
    return r.stdout


def deps(src):
    d = src if os.path.isdir(src) else os.path.dirname(src)
    f = os.path.join(d, "deps")
    if not os.path.exists(f):
        return []
    names = [l.strip() for l in open(f) if l.strip() and not l.startswith("#")]
    return [os.path.join(JARS, n) for n in names]


def files(src, ext):
    return sorted(glob.glob(os.path.join(src, "*." + ext))) if os.path.isdir(src) else [src]


def build(lang, src, out, zig_libs=(), swift_flags=(), zig_flags=(), zig_c=()):
    """build src (a file or a folder) for lang into the folder out; returns Built"""
    os.makedirs(out, exist_ok=True)
    name = os.path.splitext(os.path.basename(src.rstrip("/")))[0]
    t = time.perf_counter()
    if lang in ("C#", "C# AOT"):
        aot = "true" if lang == "C# AOT" else "false"
        proj = src if not os.path.isdir(src) else (glob.glob(os.path.join(src, "*.csproj")) or [src])[0]
        if os.path.isdir(src):
            name = os.path.splitext(os.path.basename(proj))[0]
        obj = os.path.join(out, "obj")
        args = ["dotnet", "publish", proj, "-c", "Release", "-o", out, f"-p:PublishAot={aot}", "--nologo", "-v", "q"]
        if os.path.isdir(src):
            args += [f"-p:BaseIntermediateOutputPath={obj}/", f"-p:BaseOutputPath={os.path.join(out, 'bin')}/"]
        sh(args)
        exe = os.path.join(out, name)
        cmd = [exe]
        if lang == "C#":
            size = sum(os.path.getsize(f) for f in glob.glob(os.path.join(out, "*.dll")))
        else:
            size = os.path.getsize(exe)
        clean_dotnet(src, out)
    elif lang == "Java":
        cls = os.path.join(out, "classes")
        cp = deps(src)
        sh([TOOL["Java"], "--release", "25", "-encoding", "UTF-8", "-d", cls, *(["-cp", ":".join(cp)] if cp else []), *files(src, "java")])
        jar = os.path.join(out, name + ".jar")
        sh([os.path.join(JAVA_HOME, "bin", "jar"), "--create", "--file", jar, "-C", cls, "."])
        shutil.rmtree(cls)
        cmd = [JAVA, "--enable-native-access=ALL-UNNAMED", "-cp", ":".join([jar, *cp]), "Main"]
        size = os.path.getsize(jar)
    elif lang == "Kotlin":
        cp = deps(src)
        jar = os.path.join(out, name + ".jar")
        sh(["kotlinc", *files(src, "kt"), "-include-runtime", "-jvm-target", "25", "-nowarn",
            *(["-cp", ":".join(cp)] if cp else []), "-d", jar])
        main = "MainKt" if os.path.isdir(src) else name[:1].upper() + name[1:] + "Kt"
        cmd = [JAVA, "--enable-native-access=ALL-UNNAMED", "-cp", ":".join([jar, *cp]), main]
        size = os.path.getsize(jar)
    elif lang == "Go":
        exe = os.path.join(out, name)
        cache = os.path.join(out, "gocache")
        if os.path.isdir(src):
            builds.run(["go", "build", "-trimpath", "-o", exe, "."], cwd=src, check=True, capture_output=True,
                           env={**ENV, "GOFLAGS": "-mod=mod"})
        else:
            # in the file's folder, so that a go.mod there (third-party packages) is used
            sh(["go", "build", "-trimpath", "-o", exe, os.path.abspath(src)], cwd=os.path.dirname(os.path.abspath(src)))
        cmd, size = [exe], os.path.getsize(exe)
    elif lang == "Swift":
        exe = os.path.join(out, name)
        if os.path.exists(os.path.join(src, "Package.swift")):
            scratch = os.path.join(out, "build")
            sh(["swift", "build", "-c", "release", "--package-path", src, "--scratch-path", scratch])
            bin_dir = sh(["swift", "build", "-c", "release", "--package-path", src, "--scratch-path", scratch, "--show-bin-path"]).strip()
            prods = [f for f in os.listdir(bin_dir) if os.access(os.path.join(bin_dir, f), os.X_OK) and os.path.isfile(os.path.join(bin_dir, f))]
            shutil.copy(os.path.join(bin_dir, prods[0]), exe)
            shutil.rmtree(scratch, ignore_errors=True)
        else:
            sh(["swiftc", "-O", *swift_flags, *files(src, "swift"), "-o", exe])
        cmd, size = [exe], os.path.getsize(exe)
    elif lang in ("Zig", "Zig fast"):
        exe = os.path.join(out, name)
        root = os.path.join(src, "main.zig") if os.path.isdir(src) else src
        cache = os.path.join(out, "zig-cache")
        if zig_c:  # C headers: Zig 0.16+ has no @cImport; translate-c makes a module `c` (what build.zig's addTranslateC does)
            hdr, cz = os.path.join(out, "c.h"), os.path.join(out, "c.zig")
            open(hdr, "w").write("".join(f"#include <{h}>\n" for h in zig_c))
            with open(cz, "w") as f:  # into a file: zig 0.17 translate-c spins when its output is a pipe
                subprocess.run(["zig", "translate-c", *[x for x in zig_flags if x.startswith("-I")], "-lc", hdr],
                               stdout=f, stdin=subprocess.DEVNULL, env=ENV, check=True)
            root_args = ["--dep", "c", f"-Mroot={root}", f"-Mc={cz}"]
        else:
            root_args = [root]
        sh(["zig", "build-exe", "-O", "ReleaseSafe" if lang == "Zig" else "ReleaseFast", *root_args, f"-femit-bin={exe}",
            "--cache-dir", cache, *zig_flags, *[x for l in zig_libs for x in (["-lc"] if l == "c" else ["-l" + l])], "--name", name])
        shutil.rmtree(cache, ignore_errors=True)
        cmd, size = [exe], os.path.getsize(exe)
    else:
        raise ValueError(lang)
    return Built(cmd, size, time.perf_counter() - t, out)


# Sizes with the runtime (the owner's choice of 21 December 2026 for the tables of program sizes): the smallest standard
# build that runs on a machine with nothing installed. Java and Kotlin: the jar, its libraries and a jlink image of
# only the modules that jdeps finds they use (--strip-debug --no-man-pages --no-header-files --compress zip-9).
# C#: dotnet publish self-contained, trimmed, one file. C# AOT is that already. The images are kept by module set.
IMAGES = {}


def tree_size(path):
    if os.path.isfile(path):
        return os.path.getsize(path)
    return sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(path) for f in fs if not os.path.islink(os.path.join(d, f)))


def jvm_image(jars, out):
    """size of the smallest jlink image that runs these jars"""
    bin_ = os.path.join(JAVA_HOME, "bin")
    found = {"java.base"}
    # the libraries as modules, but not those for Kotlin: they need the module kotlin.stdlib, which is in the program's jar
    libs = [j for j in jars[1:] if "kotlin" not in os.path.basename(j)]
    for jar in jars:  # one at a time: the libraries are modules, the program is not
        # with the libraries as modules; as plain jars; without --multi-release, the classes of the base version
        for mr, mp in ((True, True), (True, False), (False, False)):
            try:
                out_ = sh([os.path.join(bin_, "jdeps"), "--ignore-missing-deps", *(["--multi-release", "25"] if mr else []),
                           "--print-module-deps", *(["--module-path", ":".join(libs)] if mp and libs else []),
                           "--class-path", ":".join(jars), jar]).strip().splitlines()
            except RuntimeError:
                continue
            found.update(m for m in (out_[-1].strip() if out_ else "").split(",") if m.startswith(("java.", "jdk.")))
            break
        else:  # a module whose own modules jdeps cannot find (jackson-module-kotlin): the JDK modules it declares
            info = sh([os.path.join(bin_, "jar"), "--describe-module", "--file", jar, "--release", "25"])
            need = re.findall(r"^requires (?:transitive |static )*((?:java|jdk)\.[\w.]+)", info, re.M)
            if not need:
                raise RuntimeError(f"jdeps cannot read {jar}:\n{info}")
            found.update(need)
    mods = ",".join(sorted(found))
    if mods not in IMAGES:
        img = os.path.join(out, "jre")
        shutil.rmtree(img, ignore_errors=True)
        sh([os.path.join(bin_, "jlink"), "--add-modules", mods, "--strip-debug", "--no-man-pages", "--no-header-files",
            "--compress", "zip-9", "--output", img])
        IMAGES[mods] = tree_size(img)
        shutil.rmtree(img, ignore_errors=True)
    return IMAGES[mods]


def with_runtime(lang, src, out):
    """size in bytes of the program built for lang together with the runtime it needs (see IMAGES)"""
    if lang == "C# AOT":
        return build(lang, src, out).size
    if lang == "C#":
        proj = src if not os.path.isdir(src) else (glob.glob(os.path.join(src, "*.csproj")) or [src])[0]
        pub = os.path.join(out, "self")
        args = ["dotnet", "publish", proj, "-c", "Release", "-o", pub, "-p:PublishAot=false", "-p:SelfContained=true",
                "-p:PublishTrimmed=true", "-p:PublishSingleFile=true", "--nologo", "-v", "q"]
        if os.path.isdir(src):
            obj = os.path.join(out, "obj")
            args += [f"-p:BaseIntermediateOutputPath={obj}/", f"-p:BaseOutputPath={os.path.join(out, 'bin')}/"]
        sh(args)
        clean_dotnet(src, pub)
        size = tree_size(pub)
        shutil.rmtree(pub, ignore_errors=True)
        return size
    if lang in ("Java", "Kotlin"):
        b = build(lang, src, out)
        jar = next(x for x in b.cmd[b.cmd.index("-cp") + 1].split(":"))
        jars = [jar, *[d for d in deps(src) if lang == "Kotlin" or "kotlin" not in os.path.basename(d)]]
        return sum(map(os.path.getsize, jars)) + jvm_image(jars, out)
    raise ValueError(lang)


def clean_dotnet(src, out):
    """file-based C# apps keep their intermediate files in the user's dotnet folder; remove them"""
    shutil.rmtree(os.path.join(out, "obj"), ignore_errors=True)
    shutil.rmtree(os.path.join(out, "bin"), ignore_errors=True)
    for f in glob.glob(os.path.join(out, "*.dSYM")) + glob.glob(os.path.join(out, "*.pdb")) + glob.glob(os.path.join(out, "*.dbg")):
        shutil.rmtree(f, ignore_errors=True) if os.path.isdir(f) else os.remove(f)
    if not os.path.isdir(src):
        stem = os.path.splitext(os.path.basename(src))[0]
        runfile = os.path.expanduser("~/Library/Application Support/dotnet/runfile")
        for d in glob.glob(os.path.join(runfile, stem + "-*")):
            shutil.rmtree(d, ignore_errors=True)
    else:
        for d in ("obj", "bin"):
            shutil.rmtree(os.path.join(src, d), ignore_errors=True)


def versions():
    """one line naming the toolchains, for captions"""
    def first(cmd):
        try:
            r = subprocess.run(cmd, env=ENV, capture_output=True, text=True)
            return (r.stdout or r.stderr).strip().split("\n")[0]
        except OSError:
            return "?"
    return {"C#": ".NET " + first(["dotnet", "--version"]), "Java": first([JAVA, "-version"]),
            "Kotlin": first(["kotlinc", "-version"]), "Go": first(["go", "version"]),
            "Swift": first(["swiftc", "--version"]), "Zig": "Zig " + first(["zig", "version"])}


if __name__ == "__main__":  # bench/langs.py FILE-OR-FOLDER LANG...: build and run once
    import sys, tempfile
    src = sys.argv[1]
    for lang in sys.argv[2:] or available():
        out = tempfile.mkdtemp()
        p = source(lang, src) if not os.path.exists(src) else src
        b = build(lang, p, out)
        t = time.perf_counter()
        r = subprocess.run(b.cmd, env=ENV, capture_output=True, text=True)
        print(f"== {lang}: build {b.seconds:.2f} s, size {b.size // 1024} KB, run {time.perf_counter() - t:.3f} s")
        print(r.stdout[-400:], r.stderr[-400:])
        shutil.rmtree(out, ignore_errors=True)
