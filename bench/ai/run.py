#!/usr/bin/env python3
"""AI benchmark: how much it costs a model to get a correct program in Fledge, Rust, Go, Python, TypeScript, C++, Zig.

    bench/ai/run.py check [--tasks a,b] [--langs fdg,rs]     # reference solutions pass, starting code does what it should
    bench/ai/run.py prompt TASK LANG                          # the first prompt, as the model would get it
    bench/ai/run.py run --model PROG --budget-tokens N --out DIR [--tasks ..] [--langs ..] [--repeats 5]
    bench/ai/run.py table DIR                                 # tables of a run, from its files only

A model is a program (`--model "python3 bench/ai/models/fake.py"`): it reads one JSON request on standard input,
{"system", "messages": [{"role", "content"}], "session", "max_tokens"}, and writes one JSON answer,
{"text", "input_tokens", "output_tokens", "cache_read_tokens", "cache_write_tokens", "cost_usd", "model", "session"}.
The runner reads no API keys; programs under test run with an environment without them, in an empty folder, without
network (sandbox-exec on macOS, unshare on Linux where it is allowed).
"""
import argparse, hashlib, json, os, random, re, shlex, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
TASK_DIRS = [os.path.join(HERE, "tasks"), os.path.join(HERE, "heldout")]
CACHE = os.environ.get("FLEDGE_AI_CACHE", os.path.expanduser("~/.cache/fledge-ai-bench"))
FLEDGE = os.environ.get("FLEDGE", os.path.join(ROOT, "target", "release", "fledge"))
PY = shutil.which("python3.12") or "python3"
FEEDBACK = 4000          # characters of compiler output or of a failing case given back to the model
TEST_SECONDS = 20

LANGS = {
    "fdg": {"name": "Fledge", "file": "main.fdg", "fence": "fledge"},
    "rs": {"name": "Rust", "file": "main.rs", "fence": "rust"},
    "go": {"name": "Go", "file": "main.go", "fence": "go"},
    "py": {"name": "Python", "file": "main.py", "fence": "python"},
    "ts": {"name": "TypeScript", "file": "main.ts", "fence": "typescript"},
    "cpp": {"name": "C++", "file": "main.cpp", "fence": "cpp"},
    "zig": {"name": "Zig", "file": "main.zig", "fence": "zig"},
}
ORDER = list(LANGS)

# Names that do not exist, as each toolchain reports them: (pattern, group with the name)
UNKNOWN = {
    "fdg": [r'"code":"FDG0005","message":"[^"`]*`([^`]+)`', r'"code":"FDG0005","message":"([^"`]+)"',
            r"unknown (?:field|module)[^`]*`([^`]+)`"],
    "rs": [r"error\[E0(?:425|433|412|599|432|609|560|405|422|531|423|574)\][^`]*`([^`]+)`"],
    "go": [r"undefined: ([\w.]+)", r"has no field or method (\w+)", r"undefined \(type [^)]*has no field or method (\w+)"],
    "py": [r"NameError: name '([^']+)'", r"AttributeError: [^\n]*has no attribute '([^']+)'", r"ImportError: cannot import name '([^']+)'",
           r"ModuleNotFoundError: No module named '([^']+)'", r"TypeError: [^\n]*got an unexpected keyword argument '([^']+)'"],
    "ts": [r"TS(?:2304|2339|2305|2307|2551|2552|2724|2694|2353)[^\n]*?'([^']+)'"],
    "cpp": [r"use of undeclared identifier '([^']+)'", r"no member named '([^']+)'", r"unknown type name '([^']+)'",
            r"no type named '([^']+)'", r"no template named '([^']+)'", r"'([^']+)' file not found"],
    "zig": [r"has no member named '([^']+)'", r"use of undeclared identifier '([^']+)'", r"no field named '([^']+)'",
            r"no field or member function named '([^']+)'"],
}


def die(msg):
    print(msg, file=sys.stderr)
    sys.exit(2)


# ---------------------------------------------------------------- tasks

def task_dirs():
    out = {}
    for d in TASK_DIRS:
        if os.path.isdir(d):
            for n in sorted(os.listdir(d)):
                if os.path.exists(os.path.join(d, n, "task.md")):
                    out[n] = os.path.join(d, n)
    return out


class Task:
    def __init__(self, name, path):
        self.name, self.path = name, path
        self.meta = json.load(open(os.path.join(path, "task.json")))
        self.kind = self.meta["kind"]                 # new, change or bug
        self.text = open(os.path.join(path, "task.md")).read().strip()
        self.visible = self.cases("visible")
        self.hidden = self.cases("hidden")
        self.heldout = os.path.basename(os.path.dirname(path)) == "heldout"

    def cases(self, which):
        d = os.path.join(self.path, which)
        if not os.path.isdir(d):
            return []
        out = []
        for f in sorted(os.listdir(d)):
            if f.endswith(".in"):
                base = os.path.join(d, f[:-3])
                args = json.load(open(base + ".args")) if os.path.exists(base + ".args") else []
                out.append({"name": f"{which}/{f[:-3]}", "input": open(base + ".in").read(), "args": args,
                            "output": open(base + ".out").read()})
        return out

    def source(self, kind, lang):
        p = os.path.join(self.path, kind, LANGS[lang]["file"])
        return open(p).read() if os.path.exists(p) else None


def load_tasks(names=None):
    all_ = task_dirs()
    names = names or list(all_)
    for n in names:
        if n not in all_:
            die(f"no task {n}; tasks: {', '.join(all_)}")
    return [Task(n, all_[n]) for n in names]


# ---------------------------------------------------------------- building and running a program

def clean_env(home):
    env = {"PATH": "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin", "HOME": home, "LANG": "C.UTF-8",
           "LC_ALL": "C.UTF-8", "TMPDIR": home, "GOCACHE": os.path.join(CACHE, "go"), "GOPATH": os.path.join(CACHE, "gopath"),
           "GOTOOLCHAIN": "local", "GOPROXY": "off", "GOFLAGS": "-mod=mod", "GO111MODULE": "off",
           "DENO_DIR": os.path.join(CACHE, "deno"), "DENO_NO_UPDATE_CHECK": "1", "NO_COLOR": "1",
           "ZIG_GLOBAL_CACHE_DIR": os.path.join(CACHE, "zig"), "CARGO_HOME": os.path.join(CACHE, "cargo")}
    rustup = os.path.expanduser("~/.cargo/bin")
    if os.path.isdir(rustup):
        env["PATH"] = rustup + ":" + env["PATH"]
        env["RUSTUP_HOME"] = os.environ.get("RUSTUP_HOME", os.path.expanduser("~/.rustup"))
    return env


def jail(cmd):
    """the command without network"""
    if sys.platform == "darwin" and shutil.which("sandbox-exec"):
        return ["sandbox-exec", "-p", "(version 1)(allow default)(deny network*)", *cmd]
    if sys.platform.startswith("linux") and shutil.which("unshare") and subprocess.run(
            ["unshare", "-rn", "true"], capture_output=True).returncode == 0:
        return ["unshare", "-rn", *cmd]
    return cmd


def build_cmds(lang):
    return {
        "fdg": [[FLEDGE, "build", "main.fdg", "-o", "prog"]],
        "rs": [["rustc", "--edition", "2024", "-O", "main.rs", "-o", "prog"]],
        "go": [["go", "build", "-o", "prog", "main.go"]],
        "py": [[PY, "-m", "py_compile", "main.py"]],
        "ts": [["deno", "check", "--quiet", "main.ts"]],
        "cpp": [["clang++", "-std=c++23", "-O2", "main.cpp", "-o", "prog"]],
        "zig": [["zig", "build-exe", "-O", "ReleaseSafe", "main.zig", "-femit-bin=prog", "--cache-dir", "zig-cache"]],
    }[lang]


def run_cmd(lang):
    return {"py": [PY, "main.py"], "ts": ["deno", "run", "--quiet", "--no-remote", "--no-npm", "--allow-read", "--allow-env", "main.ts"]
            }.get(lang, ["./prog"])


def versions():
    def first(cmd):
        try:
            return subprocess.run(cmd, capture_output=True, text=True, timeout=60).stdout.strip().splitlines()[0]
        except Exception as e:
            return f"({cmd[0]}: {e})"
    return {"fdg": first([FLEDGE, "--version"]), "rs": first(["rustc", "--version"]), "go": first(["go", "version"]),
            "py": first([PY, "--version"]), "ts": first(["deno", "--version"]), "cpp": first(["clang++", "--version"]),
            "zig": "zig " + first(["zig", "version"])}


def lang_line(lang):
    return {"fdg": "Fledge 1.0 (`fledge build main.fdg`)", "rs": "Rust 1.99, edition 2024, standard library only (`rustc -O`)",
            "go": "Go 1.27, standard library only (`go build main.go`)", "py": "Python 3.12, standard library only",
            "ts": "TypeScript, run by Deno 2.9 (`deno check` in strict mode, then `deno run`); no npm packages",
            "cpp": "C++23, standard library only (`clang++ -std=c++23 -O2`, Apple clang 17)",
            "zig": "Zig 0.17.1, standard library only (`zig build-exe -O ReleaseSafe main.zig`)"}[lang]


class Result:
    def __init__(self):
        self.build_ok, self.build_out, self.build_s = False, "", 0.0
        self.passed, self.first_fail, self.test_s, self.stderr = {}, None, 0.0, ""


def evaluate(lang, code, cases):
    """builds code in an empty folder and runs every case; Result.passed maps a case name to bool"""
    r = Result()
    with tempfile.TemporaryDirectory(prefix="fai-") as d:
        home = os.path.join(d, "home")
        work = os.path.join(d, "work")
        os.makedirs(home)
        os.makedirs(work)
        for c in ("go", "gopath", "deno", "zig", "cargo"):
            os.makedirs(os.path.join(CACHE, c), exist_ok=True)
        open(os.path.join(work, LANGS[lang]["file"]), "w").write(code)
        env = clean_env(home)
        t = time.time()
        out = []
        for cmd in build_cmds(lang):
            try:
                p = subprocess.run(jail(cmd), cwd=work, env=env, capture_output=True, text=True, timeout=300)
            except subprocess.TimeoutExpired:
                out.append("the build took more than 300 s")
                break
            out.append((p.stdout + p.stderr).strip())
            if p.returncode != 0:
                break
        else:
            r.build_ok = True
        r.build_s = time.time() - t
        r.build_out = "\n".join(x for x in out if x)
        if not r.build_ok:
            return r
        t = time.time()
        for c in cases:
            try:
                p = subprocess.run(jail(run_cmd(lang) + c["args"]), cwd=work, env=env, input=c["input"].encode(),
                                   capture_output=True, timeout=TEST_SECONDS)
                got, err, code_ = p.stdout.decode(errors="replace"), p.stderr.decode(errors="replace"), p.returncode
            except subprocess.TimeoutExpired:
                got, err, code_ = "", f"(stopped after {TEST_SECONDS} s)", None
            ok = code_ == 0 and norm(got) == norm(c["output"])
            r.passed[c["name"]] = ok
            if err and len(r.stderr) < FEEDBACK:
                r.stderr += err[:FEEDBACK]
            if not ok and r.first_fail is None:
                r.first_fail = {"case": c, "got": got, "stderr": err, "code": code_}
        r.test_s = time.time() - t
    return r


def norm(s):
    return "\n".join(line.rstrip() for line in s.replace("\r\n", "\n").rstrip("\n").split("\n"))


def unknown_names(lang, text):
    names = []
    for pat in UNKNOWN[lang]:
        for m in re.finditer(pat, text):
            if m.group(1) not in names:
                names.append(m.group(1))
    return names


# ---------------------------------------------------------------- check

def check(args):
    tasks = load_tasks(args.tasks)
    langs = args.langs or ORDER
    bad = 0
    print("task".ljust(12) + "".join(l.rjust(7) for l in langs))
    for t in tasks:
        cells = []
        for lang in langs:
            ref = t.source("ref", lang)
            if ref is None:
                cells.append("-")
                bad += 1
                continue
            r = evaluate(lang, ref, t.visible + t.hidden)
            ok = r.build_ok and all(r.passed.values())
            why = "" if ok else (r.build_out[-1500:] if not r.build_ok else describe_fail(r.first_fail))
            if ok and t.kind != "new":
                st = t.source("start", lang)
                if st is None:
                    ok, why = False, "no start/ file"
                else:
                    s = evaluate(lang, st, t.visible + t.hidden)
                    old = [c["name"] for c in t.visible if c["name"] not in t.meta.get("new_visible", [])]
                    if not s.build_ok:
                        ok, why = False, "start does not build: " + s.build_out[-1500:]
                    elif not all(s.passed[n] for n in old):
                        ok, why = False, "start fails a visible test it should pass: " + describe_fail(s.first_fail)
                    elif all(s.passed.values()):
                        ok, why = False, "start passes every test"
            cells.append("ok" if ok else "FAIL")
            if not ok:
                bad += 1
                print(f"--- {t.name} {lang}:\n{why}", file=sys.stderr)
        print(t.name.ljust(12) + "".join(c.rjust(7) for c in cells), flush=True)
    sys.exit(1 if bad else 0)


def describe_fail(f):
    if not f:
        return ""
    c = f["case"]
    s = f"{c['name']}: arguments {json.dumps(c['args'])}\ninput:\n{c['input']}\nexpected output:\n{c['output']}\noutput:\n{f['got']}"
    if f["stderr"]:
        s += f"\nstandard error:\n{f['stderr']}"
    if f["code"] not in (0, None):
        s += f"\nexit code {f['code']}"
    elif f["code"] is None:
        s += f"\nstopped after {TEST_SECONDS} s"
    return s


# ---------------------------------------------------------------- prompts

def hint(lang, mode):
    if mode == "none" or (mode == "spec" and lang != "fdg"):
        return ""
    if lang == "fdg":
        return open(os.path.join(ROOT, "SPEC.md")).read().strip()
    return open(os.path.join(HERE, "hints", f"{lang}.md")).read().strip()


def system_prompt(lang, mode):
    s = ("You write complete programs. You cannot run or compile anything: answer with the whole program in one "
         "fenced code block and nothing else after it. The program reads standard input and its arguments and writes "
         "standard output; nothing else is installed.")
    h = hint(lang, mode)
    if h:
        s += f"\n\nA reference for {LANGS[lang]['name']}:\n\n{h}"
    return s


def show_case(c):
    s = ""
    if c["args"]:
        s += "Arguments: " + " ".join(shlex.quote(a) for a in c["args"]) + "\n"
    s += "Standard input:\n```\n" + c["input"] + ("" if c["input"].endswith("\n") or not c["input"] else "\n") + "```\n"
    s += "Standard output:\n```\n" + c["output"] + ("" if c["output"].endswith("\n") or not c["output"] else "\n") + "```\n"
    return s


def first_prompt(t, lang):
    L = LANGS[lang]
    s = f"Language: {lang_line(lang)}. The file is {L['file']}.\n\n{t.text}\n"
    if t.kind != "new":
        s += f"\nThe program now:\n\n```{L['fence']}\n{t.source('start', lang).rstrip()}\n```\n"
        s += "\nAnswer with the whole changed program.\n"
    s += "\nExamples:\n\n" + "\n".join(show_case(c) for c in t.visible)
    return s


def feedback(lang, r):
    if not r.build_ok:
        return "The build failed:\n\n```\n" + r.build_out[-FEEDBACK:] + "\n```\n\nAnswer with the whole corrected program."
    return ("A test failed:\n\n" + cut(describe_fail(r.first_fail), FEEDBACK) +
            "\n\nAnswer with the whole corrected program.")


def cut(s, n):
    return s if len(s) <= n else s[:n] + "\n(cut)"


def code_of(lang, text):
    blocks = re.findall(r"```([\w+#-]*)[^\n]*\n(.*?)```", text, re.S)
    if not blocks:
        return None
    want = {LANGS[lang]["fence"], lang, LANGS[lang]["name"].lower(), "c++" if lang == "cpp" else lang,
            "ts" if lang == "ts" else lang, "py" if lang == "py" else lang}
    tagged = [b for tag, b in blocks if tag.lower() in want]
    return (tagged or [b for _, b in blocks])[-1]


# ---------------------------------------------------------------- run

def ask(model, req, log):
    t = time.time()
    p = subprocess.run(shlex.split(model), input=json.dumps(req), capture_output=True, text=True, timeout=1800)
    secs = time.time() - t
    if p.returncode != 0:
        raise RuntimeError(f"model program failed ({p.returncode}): {p.stderr[-2000:]}")
    a = json.loads(p.stdout)
    a.setdefault("seconds", secs)
    log.append({"request": req, "answer": a})
    return a


def tokens_of(a):
    return (a.get("input_tokens") or 0) + (a.get("cache_read_tokens") or 0) + (a.get("cache_write_tokens") or 0) + (a.get("output_tokens") or 0)


def run(args):
    if not args.budget_tokens:
        die("--budget-tokens N is needed: the run stops before a call that could pass it")
    tasks = load_tasks(args.tasks)
    langs = args.langs or ORDER
    os.makedirs(os.path.join(args.out, "transcripts"), exist_ok=True)
    jobs = [(t, l, k) for t in tasks for l in langs for k in range(args.repeats)]
    random.Random(args.seed).shuffle(jobs)
    done = set()
    runs_path = os.path.join(args.out, "runs.jsonl")
    if os.path.exists(runs_path):                          # a stopped run goes on where it was
        for line in open(runs_path):
            j = json.loads(line)
            done.add((j["task"], j["lang"], j["repeat"]))
    spent = sum(json.loads(l)["tokens"] for l in open(runs_path)) if os.path.exists(runs_path) else 0
    json.dump({"versions": versions(), "model": args.model, "hint": args.hint, "repairs": args.repairs,
               "repeats": args.repeats, "seed": args.seed, "tasks": [t.name for t in tasks], "langs": langs,
               "max_tokens": args.max_tokens}, open(os.path.join(args.out, "setup.json"), "w"), indent=1)
    for t, lang, k in jobs:
        if (t.name, lang, k) in done:
            continue
        need = args.max_tokens * (args.repairs + 1) + 4 * len(system_prompt(lang, args.hint)) * (args.repairs + 1)
        if spent + need > args.budget_tokens:
            print(f"stopping: {spent} tokens spent, the next run could need {need}, budget {args.budget_tokens}")
            break
        log, attempts = [], []
        msgs = [{"role": "user", "content": first_prompt(t, lang)}]
        session, tokens, prev = None, 0, None
        for n in range(args.repairs + 1):
            req = {"system": system_prompt(lang, args.hint), "messages": msgs, "session": session,
                   "max_tokens": args.max_tokens, "task": t.name, "lang": lang, "attempt": n}
            a = ask(args.model, req, log)
            session = a.get("session")
            tokens += tokens_of(a)
            code = code_of(lang, a.get("text", ""))
            r = evaluate(lang, code, t.visible + t.hidden) if code is not None else None
            att = {"input_tokens": a.get("input_tokens"), "output_tokens": a.get("output_tokens"),
                   "cache_read_tokens": a.get("cache_read_tokens"), "cache_write_tokens": a.get("cache_write_tokens"),
                   "cost_usd": a.get("cost_usd"), "model_s": a.get("seconds"), "code_tokens": None,
                   "build_ok": bool(r and r.build_ok), "build_s": r.build_s if r else 0, "test_s": r.test_s if r else 0,
                   "passed": r.passed if r else {}, "unknown": unknown_names(lang, (r.build_out + r.stderr) if r else ""),
                   "no_code": code is None}
            att["code_chars"] = len(code or "")
            att["regressed"] = [c for c, ok in (prev or {}).items() if ok and not att["passed"].get(c, False)]
            attempts.append(att)
            solved = r is not None and r.build_ok and all(r.passed.values())
            if solved or n == args.repairs:
                break
            prev = att["passed"] or prev
            fb = "Answer with the whole program in one fenced code block." if r is None else feedback(lang, r)
            msgs = msgs + [{"role": "assistant", "content": a.get("text", "")}, {"role": "user", "content": fb}]
        spent += tokens
        rec = {"task": t.name, "kind": t.kind, "lang": lang, "repeat": k, "solved": solved, "first": len(attempts) == 1 and solved,
               "repairs": len(attempts) - 1, "tokens": tokens, "attempts": attempts}
        with open(runs_path, "a") as f:
            f.write(json.dumps(rec) + "\n")
        json.dump(log, open(os.path.join(args.out, "transcripts", f"{t.name}-{lang}-{k}.json"), "w"), indent=1)
        print(f"{t.name:12} {lang:4} #{k}: {'solved' if solved else 'not solved'} after {len(attempts)} answer(s), "
              f"{tokens} tokens; {spent} of {args.budget_tokens}", flush=True)


# ---------------------------------------------------------------- tables

def med(xs):
    return statistics.median(xs) if xs else None


def spread(xs):
    return f"{min(xs):g}–{max(xs):g}" if xs else ""


def table(args):
    runs = [json.loads(l) for l in open(os.path.join(args.dir, "runs.jsonl"))]
    setup = json.load(open(os.path.join(args.dir, "setup.json")))
    langs = [l for l in ORDER if any(r["lang"] == l for r in runs)]
    head = "| | " + " | ".join(LANGS[l]["name"] for l in langs) + " |\n|---|" + "---:|" * len(langs)
    rows = []

    def row(name, f):
        rows.append(f"| {name} | " + " | ".join(f([r for r in runs if r["lang"] == l]) for l in langs) + " |")

    def frac(rs, key):
        return f"{sum(r[key] for r in rs)}/{len(rs)}"

    def per_task_median(rs, f):
        by = {}
        for r in rs:
            by.setdefault(r["task"], []).append(f(r))
        return [med(v) for v in by.values()]

    row("solved at the end", lambda rs: frac(rs, "solved"))
    row("solved at the first answer", lambda rs: frac(rs, "first"))
    row("repairs, mean", lambda rs: f"{statistics.mean(r['repairs'] for r in rs):.2f}")
    row("tokens, median of a run", lambda rs: f"{med([r['tokens'] for r in rs]):,.0f}")
    row("tokens, all runs", lambda rs: f"{sum(r['tokens'] for r in rs):,}")
    row("output tokens, all runs", lambda rs: f"{sum(a['output_tokens'] or 0 for r in rs for a in r['attempts']):,}")
    row("model seconds, median of a run", lambda rs: f"{med([sum(a['model_s'] or 0 for a in r['attempts']) for r in rs]):.1f}")
    row("build seconds, median of a run", lambda rs: f"{med([sum(a['build_s'] for a in r['attempts']) for r in rs]):.1f}")
    row("names that do not exist, all runs", lambda rs: str(sum(len(a["unknown"]) for r in rs for a in r["attempts"])))
    row("runs where a repair broke a passing test", lambda rs: str(sum(1 for r in rs if any(a["regressed"] for a in r["attempts"]))))
    cost = [a.get("cost_usd") for r in runs for a in r["attempts"]]
    if any(c is not None for c in cost):
        row("cost at API prices, USD", lambda rs: f"{sum(a.get('cost_usd') or 0 for r in rs for a in r['attempts']):.2f}")
    print(f"Model: {setup['model']}; hint: {setup['hint']}; {setup['repeats']} repeats; at most {setup['repairs']} repairs\n")
    print(head)
    print("\n".join(rows))
    print("\nPer task, solved at the end:\n")
    print(head)
    for t in sorted({r["task"] for r in runs}):
        print(f"| {t} | " + " | ".join(frac([r for r in runs if r["lang"] == l and r["task"] == t], "solved") for l in langs) + " |")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    split = lambda s: [x for x in s.split(",") if x]
    c = sub.add_parser("check")
    c.add_argument("--tasks", type=split)
    c.add_argument("--langs", type=split)
    p = sub.add_parser("prompt")
    p.add_argument("task")
    p.add_argument("lang")
    p.add_argument("--hint", default="equal", choices=["equal", "spec", "none"])
    r = sub.add_parser("run")
    r.add_argument("--model", required=True)
    r.add_argument("--budget-tokens", type=int)
    r.add_argument("--out", required=True)
    r.add_argument("--tasks", type=split)
    r.add_argument("--langs", type=split)
    r.add_argument("--repeats", type=int, default=5)
    r.add_argument("--repairs", type=int, default=4)
    r.add_argument("--seed", type=int, default=1)
    r.add_argument("--max-tokens", type=int, default=16000)
    r.add_argument("--hint", default="equal", choices=["equal", "spec", "none"],
                   help="equal: every language gets a reference of about the same size (Fledge: SPEC.md); "
                        "spec: only Fledge gets one; none: nobody")
    t = sub.add_parser("table")
    t.add_argument("dir")
    a = ap.parse_args()
    if a.cmd == "check":
        check(a)
    elif a.cmd == "prompt":
        t = load_tasks([a.task])[0]
        print("=== system\n" + system_prompt(a.lang, a.hint) + "\n=== user\n" + first_prompt(t, a.lang))
    elif a.cmd == "run":
        run(a)
    else:
        table(a)


if __name__ == "__main__":
    main()
