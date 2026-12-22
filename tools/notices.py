#!/usr/bin/env python3
"""Makes THIRD-PARTY-NOTICES, which goes into every release archive (tools/dist.sh): what of others' work is in the
fledge binary and in the programs it builds, with the licence texts.

  tools/notices.py             write THIRD-PARTY-NOTICES again (after a change of Cargo.lock, vendor/ or the index)
  tools/notices.py --check     without writing: every crate of Cargo.lock, every folder of vendor/ and every source
                               with somebody's notice has an entry, and the file is up to date (tests/notices.sh)
  tools/notices.py --rust-std  first take the notices of the Rust standard library from the installed toolchain

Nothing is downloaded. Sources: vendor/notices/index.json (vendored code, data and files derived from others' work;
written by hand), `cargo metadata --offline` with the licence files in cargo's own copies of the crates, and
vendor/notices/rust-std.txt (from rustc's COPYRIGHT-library.html). --check needs neither cargo nor the crates: where
they are missing it checks names and versions only, and says so.
"""
import glob, html, json, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "THIRD-PARTY-NOTICES")
DIR = os.path.join(ROOT, "vendor", "notices")
LINE = "=" * 100


def read(*p):
    with open(os.path.join(ROOT, *p), encoding="utf-8", errors="replace") as f:
        return f.read().replace("\r\n", "\n")


def tidy(text):
    """a licence text without trailing spaces and outer blank lines"""
    return "\n".join(l.rstrip() for l in text.replace("\r\n", "\n").expandtabs(4).split("\n")).strip("\n")


def entry_text(e):
    """The licence text of an index entry: a file, or the first comment block of `text_from` that has a copyright."""
    if "text" in e:
        return tidy(read(e["text"]))
    lines = read(e["text_from"]).split("\n")
    at = next(i for i, l in enumerate(lines) if l.startswith("// Copyright"))
    end = next(i for i in range(at, len(lines)) if not lines[i].startswith("//"))
    return tidy("\n".join(re.sub(r"^// ?", "", l) for l in lines[at:end]))


def lock():
    """(name, version) of every crate in Cargo.lock except our own two"""
    ps = re.findall(r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"', read("Cargo.lock"))
    return sorted(p for p in ps if p[0] not in ("fledgelang", "fledge-build-id"))


def metadata():
    """What `cargo metadata` says without the network, or None when cargo or a crate is not there."""
    try:
        r = subprocess.run(["cargo", "metadata", "--offline", "--locked", "--format-version", "1"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
        if r.returncode == 0:
            return json.loads(r.stdout)
        why = r.stderr.strip()[-300:]
    except OSError as e:
        why = str(e)
    print(f"notices: no crate sources here ({why})", file=sys.stderr)
    return None


def linked(meta):
    """ids of the crates whose code is in the binary, on any platform: reached without build scripts and proc macros"""
    macro = {p["id"] for p in meta["packages"] if any("proc-macro" in t["kind"] for t in p["targets"])}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), [meta["resolve"]["root"]]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if d["pkg"] not in macro and any(k["kind"] is None for k in d["dep_kinds"])]
    return seen - {p["id"] for p in meta["packages"] if p["source"] is None}


WANT = [  # of several licences to choose from, the first one whose text the crate has
    ("MIT", r"MIT"), ("Apache-2.0", r"APACHE"), ("Zlib", r"ZLIB"),
]


def crate_texts(p, by_name, same):
    """(licence used, [texts]) of a crate"""
    folder = os.path.dirname(p["manifest_path"])
    files = sorted(f for f in os.listdir(folder) if re.match(r"(licen[cs]e|copying|copyright|notice|unlicense)", f, re.I) and os.path.isfile(os.path.join(folder, f)))
    spdx = (p["license"] or "").replace("/", " OR ").replace("  ", " ")
    get = lambda f: tidy(open(os.path.join(folder, f), encoding="utf-8", errors="replace").read())
    extra = [f for f in files if re.match(r"(copyright|notice)", f, re.I)]
    if not files:  # some crates of a repository come without the licence file of the repository
        if p["name"] not in same:
            sys.exit(f"notices: {p['name']} {p['version']} ({spdx}) has no licence file; name a crate with the same text in `same_text` of vendor/notices/index.json")
        other = by_name[same[p["name"]]]
        if p["license"] not in other["license"]:
            sys.exit(f"notices: {p['name']} is {p['license']}, {other['name']} is {other['license']}")
        return spdx, crate_texts(other, by_name, same)[1]
    if " AND " in spdx:  # all of them: the first choice of the bracket and the rest
        rest = [f for f in files if re.search(r"UNICODE", f, re.I)]
        if "Unicode-3.0" not in spdx or not rest:
            sys.exit(f"notices: {p['name']}: teach crate_texts {spdx}")
        return "MIT AND Unicode-3.0", [get(next(f for f in files if "MIT" in f.upper()))] + [get(f) for f in rest + extra]
    if " OR " in spdx:
        for name, pat in WANT:
            f = next((f for f in files if re.search(pat, f, re.I)), None)
            if f and name in spdx:
                return name, [get(f)] + [get(x) for x in extra]
        sys.exit(f"notices: {p['name']}: no text for {spdx} among {files}")
    return spdx, [get(f) for f in files]


def wrap(words, indent="  ", width=100):
    out, cur = [], indent
    for w in words:
        if len(cur) + len(w) > width and cur.strip():
            out.append(cur.rstrip())
            cur = indent
        cur += w + " "
    return out + [cur.rstrip()]


def mine(index):
    """The first two parts, from files of this repository only."""
    out = [tidy(index["intro"]), ""]
    for part in index["parts"]:
        out += [LINE, part["title"], LINE, "", tidy(part["about"]), ""]
        for e in part["entries"]:
            out += ["-" * 100, e["name"], "-" * 100, f"Source:  {e['source']}", f"Licence: {e['licence']}"]
            out += wrap(("Where:   " + e["where"]).split(" "), "", 100) + [""]
            if "text" in e or "text_from" in e:
                out += [entry_text(e), ""]
    return "\n".join(out)


def crates(index, meta):
    by_name = {p["name"]: p for p in meta["packages"]}
    ids, groups, build = linked(meta), {}, []
    for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        if p["source"] is None:  # our own
            continue
        who = f"{p['name']} {p['version']}"
        if p["id"] not in ids:
            build.append(who)
            continue
        spdx, texts = crate_texts(p, by_name, index["same_text"])
        key = re.sub(r"\s+", " ", "\n".join(texts))
        groups.setdefault(key, (spdx, "\n\n".join(texts), []))[2].append(who)
    out = [LINE, "3. Rust crates in the fledge binary", LINE, "",
           "From crates.io (https://crates.io/crates/NAME). Not in the programs that fledge builds. Crates that only some",
           "platforms use are listed for all. Where a crate offers several licences, the one named here is used.", ""]
    for spdx, text, names in sorted(groups.values(), key=lambda g: g[2]):
        out += ["-" * 100, *wrap([n.replace(" ", "\u00a0") + ("," if n != names[-1] else "") for n in names], ""), f"Licence: {spdx}", "-" * 100, text, ""]
    out += [LINE, "4. Rust crates used only while fledge is built", LINE, "",
            "Build scripts and macros; their code is not in the binary, so their licences ask for nothing here.", "",
            *wrap([n.replace(" ", "\u00a0") + ("," if n != build[-1] else "") for n in build], ""), ""]
    return "\n".join(out).replace("\u00a0", " ")


def rust_std():
    """vendor/notices/rust-std.txt: the notices of the crates in the standard library that rustc links"""
    sr = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True, check=True).stdout.strip()
    v = subprocess.run(["rustc", "--version"], capture_output=True, text=True, check=True).stdout.split()[1]
    libs = {os.path.basename(f)[3:].rsplit("-", 1)[0] for t in ("*-apple-darwin", "*-linux-gnu", "*-windows-gnu") for f in glob.glob(f"{sr}/lib/rustlib/{t}/lib/*.rlib")}
    own = {"alloc", "core", "std", "std_detect", "sysroot", "test", "proc_macro", "panic_abort", "panic_unwind", "unwind", "compiler_builtins",
           "profiler_builtins", "getopts", "rustc_std_workspace_alloc", "rustc_std_workspace_core", "rustc_std_workspace_std", "windows_targets", "windows_link"}
    text = lambda x: html.unescape(re.sub(r"<[^>]*>", "", x))
    found = {}
    for page in ("COPYRIGHT-library.html", "COPYRIGHT.html"):  # the library's list leaves some of its crates out
        for b in open(os.path.join(sr, "share", "doc", "rust", page), encoding="utf-8").read().split("<h3>")[1:]:
            m = re.match(r"\W*([\w-]+?)-(\d[^<]*)</h3>", b)
            name = m and m[1].replace("-", "_")
            if name in libs - own:
                found.setdefault(name, {}).setdefault(page, []).append((m[1], m[2], b))
    missing = libs - own - set(found)
    if missing:
        sys.exit(f"notices: rustc's own lists have no notice of {sorted(missing)}")
    out = [f"The Rust standard library of rustc {v} (https://github.com/rust-lang/rust).",
           "Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org). Used under the MIT licence:", "",
           tidy(re.sub(r"(?s)^.*?(?=Permission is hereby)", "", open(os.path.join(sr, "share/doc/rust/licenses/MIT.txt")).read())), "",
           "Parts of it by others: library/core/src/unicode, Copyright 1991-2024 Unicode, Inc. (Unicode-3.0, the text is",
           "in part 1); library/backtrace, Copyright 2014 Alex Crichton (MIT); library/std/src/sync/mpmc, Copyright 2019",
           "The Crossbeam Project Developers (MIT).", "",
           "Crates inside it (where several versions are named, rustc's own list does not say which one is linked):", ""]
    for name, pages in sorted(found.items()):
        best = {}
        for n, ver, b in next(iter(pages.values())):  # more than one version: which one is linked is not listed
            lic = re.search(r"<b>License:</b>(.*?)</p>", b, re.S)
            notes = [(text(f).strip(), tidy(text(t))) for f, t in re.findall(r"<summary><code>(.*?)</code></summary>\s*<pre>(.*?)</pre>", b, re.S)]
            pick = [t for f, t in notes if "MIT" in f.upper()] or [t for f, t in notes]
            if not pick:
                sys.exit(f"notices: rustc's list has no text for {n} {ver}")
            best.setdefault("\n\n".join(pick), []).append((n, ver, text(lic[1]).strip()))
        for t, vs in best.items():
            out += ["-- " + ", ".join(f"{n} {ver}" for n, ver, _ in vs) + f" ({vs[0][2]})", "", t, ""]
    with open(os.path.join(DIR, "rust-std.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out).rstrip("\n") + "\n")


def problems(index, notices):
    bad = []
    entries = [e for p in index["parts"] for e in p["entries"]]
    covered = {f for e in entries for f in e.get("files", [])}
    for d in sorted(os.listdir(os.path.join(ROOT, "vendor"))):
        if os.path.isdir(os.path.join(ROOT, "vendor", d)) and d != "notices" and not any(f.startswith(f"vendor/{d}/") or f == f"vendor/{d}" for f in covered):
            bad.append(f"vendor/{d} has no entry in vendor/notices/index.json")
    for f in sorted(covered):
        if not os.path.exists(os.path.join(ROOT, f)):
            bad.append(f"vendor/notices/index.json names {f}, which does not exist")
    # a source with a notice of somebody else in it
    for top in ("src", "std", "include", "vendor"):
        for folder, _, names in os.walk(os.path.join(ROOT, top)):
            for n in names:
                rel = os.path.relpath(os.path.join(folder, n), ROOT).replace(os.sep, "/")
                if rel.startswith("vendor/notices") or rel == "vendor/README.md" or rel in covered or any(rel.startswith(c + "/") for c in covered):
                    continue
                if re.search(r"copyright (\(c\)|©|\d{4})|SPDX-License|derived from WebGPU|generated from vk\.xml", read(rel), re.I):
                    bad.append(f"{rel} carries somebody's notice, but no entry of vendor/notices/index.json lists it in `files`")
    flat = re.sub(r"\s+", " ", notices)
    crates_part = flat[flat.find("3. Rust crates in the fledge binary"):]
    for n, v in lock():
        if not re.search(rf"(?<![\w-]){re.escape(n)} {re.escape(v)}(?![\w.+-])", crates_part):
            bad.append(f"crate {n} {v} of Cargo.lock is not in THIRD-PARTY-NOTICES")
    page = read("spec", "licenses.md")
    for e in entries:
        for m in e.get("modules", []):
            if f"`{m}`" not in page:
                bad.append(f"spec/licenses.md does not say what a program that uses `{m}` has to carry")
    return bad


def main():
    args = sys.argv[1:]
    if [a for a in args if a not in ("--check", "--rust-std")]:
        sys.exit(__doc__)
    if "--rust-std" in args:
        rust_std()
    index = json.loads(read("vendor/notices/index.json"))
    head, meta = mine(index), metadata()
    if "--check" not in args:
        if not meta:
            sys.exit("notices: needs the crates; run `cargo fetch --locked` first")
        with open(OUT, "w", encoding="utf-8", newline="\n") as f:
            f.write(head + "\n" + crates(index, meta))
        print(f"wrote {os.path.relpath(OUT)}")
    notices = read("THIRD-PARTY-NOTICES") if os.path.exists(OUT) else ""
    bad = problems(index, notices)
    if not bad and (notices != head + "\n" + crates(index, meta) if meta else not notices.startswith(head + "\n")):
        bad.append("THIRD-PARTY-NOTICES is not up to date")
    for b in bad:
        print("FAIL", b)
    if bad:
        sys.exit("FAIL notices: see above; fix vendor/notices/index.json or spec/licenses.md, then run python3 tools/notices.py")
    print("notices ok")


if __name__ == "__main__":
    main()
