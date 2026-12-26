#!/usr/bin/env python3
"""Compile time of every program of the summary charts (bench/summary.py), from source to a finished program.

  job --bench bench/compile.py PROGRAM... [--runs 5]   measure and write into bench/compile.json, after each program
    --chart   only what README.md shows: a new program, optimised and debug, and check; --rest: the other two cases
  bench/compile.py PROGRAM... --check                  build everything once and compare the outputs, writes nothing
  Then python3 bench/charts.py makes bench/compile.md and the charts. --only fledge: only this language (or rust,go),
  the numbers of the others stay. FLEDGE=PATH: another fledge than target/release/fledge; its commit is written down.
  A build that takes more than 2 s is repeated 3 times, not 5. Before each round it waits up to 2 minutes while other
  programs use more than half a core. With more than 4 cores in use after that, the program is left out and tried once
  more after the others; the exit code is 4 when it fails again. What else was running stands in compile.json ("busy").

Commands and flags: those of the run time tables (bench/run.py, bench/langs.py, bench/parallel/bench.py), and for
the debug builds the same without optimisation. Three cases, each the best of the runs, the languages taking turns:
- clean:   every cache of the tool is empty, so work that a tool does once for all programs counts too.
- next:    the tool has built another program before; this program was never built. The folder is new and the caches
           are a copy of those after that other program, so nothing of this program can be in them.
- check:   only looking for errors, no program made; a program that was never checked, caches as in "next". Not Kotlin.
- rebuild: one line was added to the program since its last build; the caches and outputs of that build are there.
Every tool gets its own cache folders under target/compile; the caches of the user are not touched. Downloads are
not counted: packages are there already. Compiler servers (.NET) are off.
"""
import glob, importlib.util, json, os, platform, re, shutil, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import langs as other  # noqa: E402
from summary import PARALLEL, PROGRAMS, dump  # noqa: E402

WORK = os.path.join(ROOT, "target", "compile")
FILE = os.path.join(HERE, "compile.json")
BREW = "/opt/homebrew/opt"
EXT = {"fledge": "fdg", "c": "c", "cpp": "cpp", "rust": "rs", "zig": "zig", "zig-fast": "zig", "go": "go", "swift": "swift",
       "csharp": "cs", "csharp-aot": "cs", "java": "java", "kotlin": "kt"}
DIR = {"fledge": "fledge", "c": "c", "cpp": "cpp", "rust": "rust/src/bin", "zig-fast": "zig", "go": "go", "swift": "swift",
       "csharp": "csharp", "java": "java", "kotlin": "kotlin"}  # bench/parallel; its Zig programs are ReleaseFast
# the tools with a cache that programs share, and the small program that fills it for "next"
WARM = {"fledge": 'fn main() {\n\tprint("hello")\n}\n', "go": None,
        "zig": 'const std = @import("std");\npub fn main(init: std.process.Init) !void {\n    _ = init;\n    std.debug.print("hello\\n", .{});\n}\n',
        "swift": 'import Foundation\nimport Dispatch\nprint("hello", ProcessInfo.processInfo.processIdentifier)\n',
        "csharp": 'Console.WriteLine("hello");\n'}
WARM["zig-fast"], WARM["csharp-aot"] = WARM["zig"], WARM["csharp"]
EDIT = {"fdg": 'print("edit %d")', "c": '__builtin_printf("edit %d\\n");', "cpp": '__builtin_printf("edit %d\\n");', "rs": 'println!("edit %d");',
        "zig": 'std.debug.print("edit %d\\n", .{});', "go": 'println("edit %d")', "swift": 'print("edit %d")',
        "java": 'System.out.println("edit %d");', "kt": 'println("edit %d")', "cs": 'Console.WriteLine("edit %d");'}


def parallel_bench():
    spec = importlib.util.spec_from_file_location("parallel_bench", os.path.join(HERE, "parallel", "bench.py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def busy():
    """other programs that use more than half a core now, as `job --bench` looks for them, and how many cores in all"""
    if platform.system() != "Darwin":
        return "", 0
    r = subprocess.run(["top", "-l", "2", "-n", "12", "-s", "2", "-stats", "pid,cpu,command"], capture_output=True, text=True).stdout
    rows = [l.split(None, 2) for l in r.split("PID")[-1].split("\n")[1:] if l.strip()]
    rows = [(name.strip(), float(cpu)) for pid, cpu, name in rows if float(cpu) > 50 and name.strip() != "top"]
    return ", ".join(f"{name} {cpu:.0f}%" for name, cpu in rows), sum(cpu for _, cpu in rows) / 100


def quiet():
    """busy(), after waiting for other programs to end"""
    for _ in range(12):
        b = busy()
        if not b[0]:
            break
        time.sleep(7)
    return b


def edit(text, ext, n):
    """the program with one more line, which prints"""
    line = EDIT[ext] % n
    if ext == "swift" or (ext == "fdg" and not re.search(r"^fn main\(", text, re.M)):  # top-level statements: at the end
        return text.rstrip() + "\n" + line + "\n"
    if ext == "cs":
        text = re.sub(r"(static void Run\([^)]*\)) => (.*;)", r"\1\n{\n\2\n}", text)
    if ext == "cs" and not re.search(r"static void Run\(", text):  # top-level statements: after the comments and usings
        lines = text.split("\n")
        i = next(i for i, l in enumerate(lines) if l.strip() and not re.match(r"//|using [\w.]+;|using \w+ =|#", l.strip()))
        return "\n".join([*lines[:i], line, *lines[i:]])
    head = r"(static void Run\([^)]*\)\s*\{)" if ext == "cs" else \
        r"^((?:[ \t]*(?:public |static |void |pub |fn |func |fun |int )+)main\([^)]*\)[^{\n]*\{)"
    new, k = re.subn(head, lambda m: m.group(1) + "\n" + line + "\n", text, count=1, flags=re.M)
    if k != 1:
        sys.exit(f"no main found in the .{ext} program")
    return new


class Tool:
    """one language in one mode, for one program"""

    def __init__(self, lang, mode, prog):
        self.lang, self.mode, self.prog, self.par = lang, mode, prog, prog in PARALLEL
        self.id = lang if mode == "release" else lang + " debug"
        self.ext = EXT[lang]
        name = prog.capitalize() if self.par and self.ext in ("java", "cs") else prog
        self.name = f"{name}.{self.ext}"
        self.path = os.path.join(HERE, "parallel", DIR.get(lang, "-"), self.name) if self.par else os.path.join(HERE, prog, self.name)
        self.base = os.path.join(WORK, prog, self.id.replace(" ", "-"))
        self.cache = os.path.join(self.base, "cache")  # the same path in every case: Swift's cache has it inside

    def folder(self, case):
        self.dir = os.path.join(self.base, case)
        shutil.rmtree(self.dir, ignore_errors=True)
        for d in ("src", "out"):
            os.makedirs(os.path.join(self.dir, d))
        shutil.rmtree(self.cache, ignore_errors=True)
        os.makedirs(self.cache)

    def write(self, text):
        src = os.path.join(self.dir, "src")
        self.src = os.path.join(src, self.name)
        if self.par and self.lang == "rust":
            for f in ("Cargo.toml", "Cargo.lock"):
                if not os.path.exists(os.path.join(src, f)):
                    shutil.copy(os.path.join(HERE, "parallel", "rust", f), src)
            os.makedirs(os.path.join(src, "src", "bin"), exist_ok=True)
            self.src = os.path.join(src, "src", "bin", self.name)
        if self.par and self.lang == "csharp" and not os.path.exists(os.path.join(src, "Program.cs")):
            # the project holds all workloads; here only this one, so Program.cs names no other
            p = os.path.join(HERE, "parallel", "csharp")
            shutil.copy(os.path.join(p, "parallel.csproj"), src)
            with open(os.path.join(p, "Program.cs"), encoding="utf-8") as f:
                main, k = re.subn(r"args\[0\] switch\s*\{.*?\};", self.prog.capitalize() + ".Run;", f.read(), flags=re.S)
            assert k == 1
            with open(os.path.join(src, "Program.cs"), "w", encoding="utf-8") as f:
                f.write(main)
        with open(self.src, "w", encoding="utf-8") as f:
            f.write(text)

    def text(self):
        with open(self.path, encoding="utf-8") as f:
            return f.read()

    def commands(self):
        """(build commands, environment, command that runs the program)"""
        o, cache, src, par, opt = os.path.join(self.dir, "out"), self.cache, self.src, self.par, self.mode == "release"
        exe, env, only = os.path.join(o, self.prog), {}, self.mode == "check"
        level = "-O3" if opt else "-O0"
        if self.lang == "fledge":
            env["FLEDGE_CACHE"] = cache
            if only:
                return [[os.path.join(WORK, "fledge"), "check", src]], env, None
            return [[os.path.join(WORK, "fledge"), "build", *(["--release"] if opt else []), *(["--native"] if par and opt else []),
                     src, "-o", exe]], env, [exe]
        if self.lang == "c":
            x = ["-mcpu=native", "-Xclang", "-fopenmp", f"-I{BREW}/libomp/include"] if par else []
            y = [f"-L{BREW}/libomp/lib", "-lomp", "-lpthread"] if par else []
            if only:
                return [["clang", *x, "-fsyntax-only", src]], env, None
            return [["clang", level, *x, src, "-o", exe, *y, "-lm"]], env, [exe]
        if self.lang == "cpp":
            x = ["-std=c++20", level, "-mcpu=native", f"-I{BREW}/tbb/include"] if par else ["-std=c++17", level]
            y = [f"-L{BREW}/tbb/lib", "-ltbb", f"-Wl,-rpath,{BREW}/tbb/lib", "-lpthread"] if par else []
            if only:
                return [["clang++", *(a for a in x if a != level), "-fsyntax-only", src]], env, None
            return [["clang++", *x, src, "-o", exe, *y]], env, [exe]
        if self.lang == "rust":
            if par:
                env["CARGO_TARGET_DIR"] = cache
                return [["cargo", "check" if only else "build", "--offline", *(["--release"] if opt else []), "-q", "--manifest-path",
                         os.path.join(self.dir, "src", "Cargo.toml"), "--bin", self.prog]], \
                    env, [os.path.join(cache, "release" if opt else "debug", self.prog)]
            if only:
                return [["rustc", "--edition=2021", "--emit=metadata", src, "-o", exe + ".rmeta"]], env, None
            return [["rustc", *(["-Copt-level=3", "-Ccodegen-units=1"] if opt else []), "--edition=2021", src, "-o", exe]], env, [exe]
        if self.ext == "zig":
            how = "Debug" if not opt else "ReleaseFast" if self.lang == "zig-fast" else "ReleaseSafe"
            # the first cache belongs to the program's folder and is new with it; the global one is shared by programs
            return [["zig", "build-exe", "-O", how, src, "-fno-emit-bin" if only else f"-femit-bin={exe}", "--cache-dir", os.path.join(o, "zig-cache"),
                     "--global-cache-dir", cache, "--name", self.prog]], env, [exe]
        if self.lang == "go":
            env.update(GOCACHE=cache, GOTOOLCHAIN="local")
            if only:
                return [["go", "vet", src]], env, None
            return [["go", "build", *([] if opt else ["-gcflags=-N -l"]), *([] if par else ["-trimpath"]), "-o", exe, src]], env, [exe]
        if self.lang == "swift":
            if only:
                return [["swiftc", "-typecheck", "-module-cache-path", cache, src]], env, None
            return [["swiftc", "-O" if opt else "-Onone", *(["-wmo"] if par and opt else []), "-module-cache-path", cache, src, "-o", exe]], env, [exe]
        if self.ext == "cs":
            # programs of one file keep their intermediate files in the home folder
            env.update(HOME=cache, DOTNET_CLI_HOME=cache, NUGET_PACKAGES=os.path.join(WORK, "nuget"), DOTNET_CLI_TELEMETRY_OPTOUT="1",
                       DOTNET_NOLOGO="1", DOTNET_GENERATE_ASPNET_CERTIFICATE="false", DOTNET_ADD_GLOBAL_TOOLS_TO_PATH="false",
                       DOTNET_SKIP_FIRST_TIME_EXPERIENCE="1", MSBUILDDISABLENODEREUSE="1", DOTNET_CLI_USE_MSBUILD_SERVER="0",
                       UseSharedCompilation="false")
            conf = "Release" if opt else "Debug"
            if only:
                return [["dotnet", "build", os.path.join(self.dir, "src") if par else src, "-c", conf, "-o", o, "-p:ProduceOnlyReferenceAssembly=true",
                         "--nologo", "-v", "q"]], env, None
            if par:
                return [["dotnet", "build", os.path.join(self.dir, "src"), "-c", conf, "-o", o, "--nologo", "-v", "q"]], \
                    env, [os.path.join(o, "parallel"), self.prog]
            aot = "true" if self.lang == "csharp-aot" else "false"
            return [["dotnet", "publish", src, "-c", conf, "-o", o, f"-p:PublishAot={aot}", "--nologo", "-v", "q"]], env, [exe]
        if self.lang == "java":
            cls = os.path.join(o, "classes")
            if only:
                return [[f"{BREW}/openjdk@27/bin/javac" if par else other.TOOL["Java"], "-XDshould-stop.ifNoError=FLOW", "-proc:none",
                         *([] if par else ["--release", "25", "-encoding", "UTF-8"]), "-d", cls, src]], env, None
            if par:
                return [[f"{BREW}/openjdk@27/bin/javac", "-proc:none", "-d", cls, src]], env, \
                    [f"{BREW}/openjdk@27/bin/java", "-Xss64m", "-cp", cls, self.prog.capitalize()]
            jar = exe + ".jar"
            return [[other.TOOL["Java"], "--release", "25", "-encoding", "UTF-8", "-d", cls, src],
                    [os.path.join(other.JAVA_HOME, "bin", "jar"), "--create", "--file", jar, "-C", cls, "."]], env, [other.JAVA, "-cp", jar, "Main"]
        jar, main = exe + ".jar", self.prog.capitalize() + "Kt"  # Kotlin
        env["JAVA_HOME"] = other.JAVA_HOME
        if par:
            lib, std = PAR.kotlin_libs(), PAR.kotlin_stdlib()
            return [["kotlinc", "-nowarn", "-jvm-target", "25", "-cp", lib, src, "-d", jar]], env, \
                [f"{BREW}/openjdk@27/bin/java", "-Xss64m", "-cp", f"{jar}:{lib}:{std}", main]
        return [["kotlinc", src, "-include-runtime", "-jvm-target", "25", "-nowarn", "-d", jar]], env, [other.JAVA, "-cp", jar, main]

    def build(self):
        """seconds of the build"""
        cmds, env, self.run = self.commands()
        env = {**{k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL")}, **env}
        t = time.perf_counter()
        for c in cmds:
            r = subprocess.run(c, env=env, cwd=os.path.join(self.dir, "src"), stdin=subprocess.DEVNULL, capture_output=True, text=True)
            if r.returncode:
                sys.exit(f"{self.id}: {' '.join(c)}\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
        return time.perf_counter() - t

    def output(self, args):
        env = {**os.environ, "THREADS": "4", "FLEDGE_THREADS": "4"}
        r = subprocess.run([*self.run, *args], env=env, capture_output=True, text=True)
        if r.returncode:
            sys.exit(f"{self.id}: exit code {r.returncode}\n{r.stderr[-2000:]}")
        return r.stdout.strip(), r.stderr

    def warm(self):
        """the caches after another program, made once; "next" starts from a copy"""
        if self.lang not in WARM:
            return
        self.folder("warm")
        prog, par = self.prog, self.par
        self.prog, self.src = "other", os.path.join(self.dir, "src", "other." + self.ext)
        if self.lang == "go":  # the standard library, which Go builds once for all programs
            env = {**os.environ, **self.commands()[1]}
            subprocess.run(["go", "build", *([] if par else ["-trimpath"]), "std"], env=env, cwd=self.dir, check=True)
            if self.mode == "check":  # vet keeps what it found out about the standard library
                subprocess.run(["go", "vet", "std"], env=env, cwd=self.dir, capture_output=True)
        else:
            with open(self.src, "w", encoding="utf-8") as f:
                f.write(WARM[self.lang])
            self.par = par and self.ext != "cs"  # one file, also where the program is a project
            self.build()
        self.prog, self.par = prog, par
        time.sleep(1)  # Zig and Fledge may still write into their caches after they ended; a rename failed then
        subprocess.run(["cp", "-Rp", self.cache, self.cache + ".warm"], check=True)

    def fresh(self, case):
        self.folder(case)
        if case in ("next", "check") and self.lang in WARM:
            os.rmdir(self.cache)
            # Go never changes a file of its cache, so links do; its cache has thousands of files
            subprocess.run(["cp", "-Rpl" if self.lang == "go" else "-cRp", self.cache + ".warm", self.cache], check=True)
        self.write(self.text())


def tools(prog, only):
    out = []
    for lang in EXT:
        for mode in ("release", "debug", "check"):
            if mode == "check" and lang in ("zig-fast", "csharp-aot", "kotlin"):
                continue
            if mode == "debug" and lang in ("zig-fast", "csharp-aot", "java", "kotlin"):
                continue  # Java and Kotlin have one kind of build
            t = Tool(lang, mode, prog)
            if t.par and lang == "zig":
                if mode == "release":
                    continue  # built with ReleaseFast there: "zig-fast"
                t.path = Tool("zig-fast", mode, prog).path
            if os.path.exists(t.path) and (not only or lang in only):
                out.append(t)
    return out


def main():
    global PAR
    args = sys.argv[1:]
    check = "--check" in args
    runs = int(args[args.index("--runs") + 1]) if "--runs" in args else 1 if check else 5
    chart, rest = "--chart" in args, "--rest" in args
    only = args[args.index("--only") + 1].split(",") if "--only" in args else None
    PAR = parallel_bench()
    os.makedirs(WORK, exist_ok=True)
    # the same compiler for the whole run, also if target/release/fledge is built again meanwhile
    subprocess.run(["cp", "-f", os.environ.get("FLEDGE", os.path.join(ROOT, "target", "release", "fledge")), os.path.join(WORK, "fledge")], check=True)
    nuget = os.path.join(WORK, "nuget")  # the packages that PublishAot needs, copied from the user's, so that nothing is fetched
    if not os.path.exists(nuget):
        os.makedirs(nuget)
        for p in glob.glob(os.path.expanduser("~/.nuget/packages/*")):
            if "ilcompiler" in p or "illink" in p or "app.runtime" in p:
                subprocess.run(["cp", "-R", p, nuget], check=True)
    had = sorted(os.listdir(nuget))
    todo = [a for a in args if a in PROGRAMS + PARALLEL]
    tried, skipped = [], []
    while todo:
        prog = todo.pop(0)
        shutil.rmtree(os.path.join(WORK, prog), ignore_errors=True)  # of a run that was stopped
        others = []
        load, began = os.getloadavg()[0], time.time()
        ts = [t for t in tools(prog, only) if not (rest and t.mode == "check")]
        done = True
        for t in ts:
            t.warm()
        arg = PAR.own_args(prog, PAR.OWN[prog]["check"]) if prog in PARALLEL else []
        best, outs = {}, {}
        for r in range(runs):
            others.append(busy() if check else quiet())
            if others[-1][1] > 4 and not check:
                print(f"{prog}: other programs use {others[-1][1]:.1f} cores, so this is not written: {others[-1][0]}", flush=True)
                done = False
                break
            now = [t for t in ts if r < 3 or max(v for (_, i), v in best.items() if i == t.id) <= 2]
            for case in ("clean", "rebuild", "next", "check"):  # rebuild needs what clean left
                for t in now:
                    if (case == "check") != (t.mode == "check"):
                        continue
                    if case == "next" and t.lang not in WARM:
                        continue  # no cache that programs share: the same as clean
                    if chart and (case == "rebuild" or case == "clean" and t.lang in WARM) or rest and case == "next":
                        continue
                    if case == "rebuild":
                        t.dir = os.path.join(t.base, "clean")
                        t.write(edit(t.text(), t.ext, r + 1))
                    else:
                        t.fresh(case)
                    s = t.build()
                    k = (case, t.id)
                    best[k] = min(s, best.get(k, s))
                    if r or case == "check":
                        continue
                    out, err = t.output(arg)
                    if case == "rebuild":
                        if "edit 1" not in out + err:
                            sys.exit(f"{t.id}: the rebuilt program is not the changed one")
                        out = "\n".join(l for l in out.split("\n") if l != "edit 1")
                    outs[k] = out.strip()
        if not done:
            shutil.rmtree(os.path.join(WORK, prog), ignore_errors=True)
            (skipped if prog in tried else todo).append(prog)
            tried.append(prog)
            continue
        if len(set(outs.values())) != 1:
            sys.exit(f"{prog}: outputs differ: { {k: v[:80] for k, v in outs.items()} }")
        cases = ("clean", "next", "rebuild", "check")
        for case in cases:
            print(f"{prog} {case}: " + ", ".join(f"{i} {best[case, i]:.3g}" for i in dict.fromkeys(t.id for t in ts) if (case, i) in best), flush=True)
        print(f"{prog}: {time.time() - began:.0f} s in all, load {load:.0f}-{os.getloadavg()[0]:.0f}", flush=True)
        if not check:
            d = {}
            if os.path.exists(FILE):
                with open(FILE, encoding="utf-8") as f:
                    d = json.load(f)
            row = d.setdefault("programs", {}).setdefault(prog, {})
            how = dict(date=time.strftime("%Y-%m-%d"), load=[round(load), round(os.getloadavg()[0])], runs=runs,
                       busy="; ".join(b[0] for b in others if b[0]))
            if not only or "fledge" in only:
                how["fledge"] = subprocess.run([os.path.join(WORK, "fledge"), "--version"], capture_output=True, text=True).stdout.strip()
            if only:  # these languages were measured apart from the others
                row.setdefault("again", {}).update({l: how for l in only})
            elif rest:
                row["rest"] = how
            else:
                row.update(how)
                row.pop("again", None)
            for case in cases:
                row.setdefault(case, {}).update({t.id.replace(" check", ""): float(f"{best[case, t.id]:.3g}") for t in ts if (case, t.id) in best})
            mac = platform.system() == "Darwin"
            d["machine"] = "Apple M3 Ultra, macOS " + platform.mac_ver()[0] if mac else platform.platform()
            d["versions"] = other.versions()
            with open(FILE, "w", encoding="utf-8", newline="\n") as f:
                f.write(dump(d) + "\n")
        shutil.rmtree(os.path.join(WORK, prog), ignore_errors=True)
    if sorted(os.listdir(nuget)) != had:
        sys.exit("dotnet fetched packages during the run; they are there now, so measure again")
    if skipped:
        print("not measured, other programs were running: " + ", ".join(skipped))
        sys.exit(4)


if __name__ == "__main__":
    main()
