"""Measure four independent interning prototypes without changing the shipped compiler.

From the repo root, after a release build:
    job python3 bench/intern/run.py build
    job --bench python3 bench/intern/run.py run
"""
from pathlib import Path
import re
import resource
import shutil
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
TEMP = Path("target/intern")
FLEDGE = Path("target/release/fledge")
ROWS = ("id", "literal", "json", "csv")
N = 300_000


def replace(src, old, new):
    if src.count(old) != 1:
        raise ValueError(f"source changed: {old}")
    return src.replace(old, new)


def lexer(row):
    # A bounded table per lex, no process-wide ownership. Leave the other kind of token alone.
    src = Path("src/lexer.rs").read_text()
    if row == "base":
        return src
    kind = "Id" if row == "id" else "Str"
    src = replace(src, kind+"(String),", kind+"(std::sync::Arc<str>),")
    src = replace(src, "    let mut nl = true;", """    let mut cache: [Option<std::sync::Arc<str>>; 64] = std::array::from_fn(|_| None);
    let mut intern = |s: &str| {
        let slot = &mut cache[(s.as_bytes().last().copied().unwrap_or(0) as usize) & 63];
        if let Some(old) = slot {
            if &**old == s { return old.clone(); }
        }
        let text = std::sync::Arc::<str>::from(s);
        *slot = Some(text.clone());
        text
    };
    let mut nl = true;""")
    if row == "id":
        return replace(src, "T::Id(w.to_string())", "T::Id(intern(w))")
    return replace(src, "T::Str(v)\n", "T::Str(intern(&v))\n")


HELPER = """
fn _intern(cache: [str], s: str, a: int, b: int) -> str {
    if b<=a { return "" }
    let i = s[b-1]%len(cache)
    let old = cache[i]
    if len(old)==b-a {
        var k = 0
        while k<len(old)&&old[k]==s[a+k] { k += 1 }
        if k==len(old) { return old }
    }
    let t = slice(s, a, b)
    cache[i] = t
    return t
}
"""


def module(row):
    src = Path(f"std/{row}.fdg").read_text()
    src += HELPER
    if row == "json":
        src = replace(src, "struct Reader {", "struct Reader {\n\t_cache: [str]")
        src = replace(src, "return Reader { s: text,", 'return Reader { _cache: array(64, ""), s: text,')
        src = replace(src, "r.key = string(r)", "r.key = _string(r, true)")
        src = replace(src, "fn string(r: Reader) -> str {", """fn string(r: Reader) -> str {
    return _string(r, false)
}

fn _string(r: Reader, key: bool) -> str {""")
        return replace(src, "\t\treturn slice(s, start, i)", "\t\tif key { return _intern(r._cache, s, start, i) }\n\t\treturn slice(s, start, i)")
    src = replace(src, "var fields: [str] = []\n\twhile i<n", """var fields: [str] = []
    var cache: [str] = []
    if i==0 { cache = array(64, "") }
    while i<n""")
    for end in ("i", "end"):
        old = f"push(fields, slice(s, from, {end}))"
        src = replace(src, old, f"if r.i==0 {{ push(fields, _intern(cache, s, from, {end})) }} else {{ {old} }}")
    return src


def build():
    TEMP.mkdir(exist_ok=True)
    for variant in ("base", "id", "literal"):
        (TEMP / "lexer.rs").write_text(lexer(variant))
        shutil.copy(HERE / "lex.rs", TEMP)
        subprocess.run(["rustc", "--edition=2021", "-O", TEMP / "lex.rs", "-L", "target/release/deps",
                        "--extern", "fledge=target/release/libfledge.rlib", "-o", TEMP / variant], check=True)
    # Build a private copy. Only a built-in module can pass text directly to its C helpers.
    tree = TEMP / "compiler"
    tree.mkdir(exist_ok=True)
    for name in ("Cargo.toml", "Cargo.lock", "SPEC.md", "build.rs"):
        shutil.copy(name, tree)
    for name in ("src", "std", "vendor", "spec", "editors", "tools/build_id"):
        shutil.copytree(name, tree / name, dirs_exist_ok=True)
    for row in ("json", "csv"):
        (tree / f"std/{row}.fdg").write_text(module(row))
    subprocess.run(["cargo", "build", "--release", "--offline"], cwd=tree, check=True)
    build_examples(tree)


def build_examples(tree):
    for row in ("json", "csv"):
        for compiler, name in [(FLEDGE, row+"-base"), (tree / "target/release/fledge", row)]:
            subprocess.run([compiler, "build", "--release", HERE / f"{row}_keys.fdg", "-o", TEMP / name], check=True)
    for row in ROWS:
        for kind in ("repeated", "unique"):
            with (TEMP / f"{row}-{kind}.txt").open("w") as f:
                if row == "json":
                    f.write("[")
                for i in range(N):
                    name = f"customer_name_{i if kind=='unique' else i%8:08d}"
                    if i:
                        f.write("," if row in ("csv", "json") else " ")
                    f.write({"id": name, "literal": f'"{name}"', "json": '{"'+name+'":0}', "csv": name}[row])
                if row in ("csv", "json"):
                    f.write("]" if row == "json" else "\n")


def sample(exe, path):
    def cpu():
        usage = resource.getrusage(resource.RUSAGE_CHILDREN)
        return usage.ru_stime + usage.ru_utime
    start = cpu()
    p = subprocess.run(["/usr/bin/time", "-l", TEMP / exe, path], capture_output=True, text=True)
    elapsed = cpu() - start
    if p.returncode or p.stdout.strip() != str(N):
        raise ValueError(f"{exe} {path}: {p.stdout} {p.stderr}")
    kb = int(re.search(r"(\d+)\s+maximum resident set size", p.stderr)[1]) / 1024
    return elapsed * 1000, kb


def compare(runs):
    print("workload distribution CPU ms before after, peak KiB before after")
    for row in ROWS:
        base = "base" if row in ("id", "literal") else row + "-base"
        for kind in ("repeated", "unique"):
            samples = {base: [], row: []}
            for i in range(runs + 1):
                for exe in (reversed(samples) if i % 2 else samples):
                    result = sample(exe, TEMP / f"{row}-{kind}.txt")
                    if i:
                        samples[exe].append(result)
            print(row, kind, *(round(statistics.median(x[m] for x in v), 3)
                               for m in (0, 1) for v in samples.values()), flush=True)


if __name__ == "__main__":
    if sys.argv[1:] == ["build"]:
        build()
    elif sys.argv[1:] == ["run"] and sys.platform == "darwin":
        compare(11)
    else:
        sys.exit("use build or run (macOS)")
