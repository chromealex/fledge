#!/usr/bin/env python3
"""Builds the website of Fledge (GitHub Pages, .github/workflows/pages.yml) into OUT:

  index.html       what Fledge is, install, links
  docs/            SPEC.md, the topics (spec/*.md), a page per standard module (spec/modules/NAME.md and the
                   functions of std/NAME.fdg), a page per error code (spec/codes.md), moving from other languages
                   (spec/from/*.md), a page per package of algorithms (packages/NAME/README.md); search.json is the index of the search box (search.js), all in the page
  bench/           charts of cpu, gpu, memory and tokens from bench/summary.json (tools/site/bench_page.py)
  benchmarks/      all benchmark tables: bench/README.md, or README.md while they are there
  play/            the playground: tools/play built for wasm32 runs in a Web Worker; nothing goes to a server

Usage: python3 tools/site.py OUT [--wasm FILE]   (FILE: fledge-play.wasm from tools/play/build.sh; without it /play
says that it was not built). Only the standard library of Python; the pages are plain HTML and CSS.
"""
import gzip
import html
import json
import os
import re
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "https://github.com/chromealex/fledge"
SRC = REPO + "/blob/main/"
SITE = os.path.join(ROOT, "tools", "site")
sys.path.insert(0, SITE)
import bench_page  # noqa: E402
# True until version 1.0.0 is released: a notice on every page, no working installers yet, and benchmark numbers that
# are out of date or being measured again are left out (see current_numbers). The release sets it to False.
PREVIEW = True


# Install lines, read from README.md when it has them (## Install), else these.
INSTALL = [
    ("macOS and Linux", "curl -fsSL https://raw.githubusercontent.com/chromealex/fledge/main/install.sh | sh"),
    ("Windows (PowerShell)", "irm https://raw.githubusercontent.com/chromealex/fledge/main/install.ps1 | iex"),
]


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


# The line under the heading of each experimental page of spec/
MARKER = "Experimental in 1.0: may change in a 1.x release (`fledge spec stability`)."

# Standard modules that the playground and wasm32 builds lack
NO_WASM = re.findall(r'^    \("(\w+)"', read("src/stdlib.rs").split("pub const WASM_MISSING")[1].split("];")[0], re.M)
# These are not in that list: they reach the JavaScript, Objective-C or Windows around a program, and the playground
# (tools/play/src/main.rs) refuses them for that.
NO_WASM = sorted(NO_WASM + [m for m in ("com", "js", "objc", "webgl", "webgpu") if os.path.isfile(os.path.join(ROOT, "std", m + ".fdg"))])


def esc(s):
    return html.escape(s, quote=True)


def slug(s):
    s = re.sub(r"<[^>]+>", "", s)
    s = re.sub(r"[`*]", "", s).lower()
    s = re.sub(r"[^a-z0-9_\- ]", "", s).strip()
    return re.sub(r"[\s]+", "-", s) or "section"


# ---- Fledge code ----

KEYWORDS = set("fn struct enum test let var if else while for in return break continue assert true false match use const extern link parallel lock as fail exit spawn pub none".split())
TYPES = set("int long u64 i128 u128 f32 f64 float double bool str byte sbyte short ushort uint ulong i8 u8 i16 u16 u32 i32 i64 ptr void".split())
TOKEN = re.compile(r'(?P<c>//[^\n]*)|(?P<s>[$@]{0,2}"(?:\\.|""|[^"\\])*")|(?P<ch>\'(?:\\.|[^\'\\])\')|(?P<n>\b\d[\d_]*(?:\.\d+)?(?:e[+-]?\d+)?\b|\b0x[0-9a-fA-F_]+\b)|(?P<w>\b[A-Za-z_]\w*\b)')


def highlight(code):
    out, at = [], 0
    for m in TOKEN.finditer(code):
        out.append(esc(code[at:m.start()]))
        t, k = m.group(0), m.lastgroup
        cls = {"c": "cm", "s": "st", "ch": "st", "n": "nu"}.get(k)
        if k == "w":
            cls = "kw" if t in KEYWORDS else "ty" if t in TYPES else None
        out.append(f'<span class="{cls}">{esc(t)}</span>' if cls else esc(t))
        at = m.end()
    out.append(esc(code[at:]))
    return "".join(out)


def looks_fledge(code):
    return bool(re.search(r"^\s*(fn|struct|enum|test|use|let|var)\b", code, re.M))


# ---- Markdown: the subset the spec pages use ----

class Md:
    """Markdown to HTML. `link(url)` maps a link target (repo-relative .md files to pages)."""

    def __init__(self, link, base=""):
        self.link, self.base = link, base
        self.heads = []  # (level, id, text) of each heading

    def inline(self, s):
        codes = []

        def keep(m):
            codes.append(f"<code>{esc(m.group(2))}</code>")
            return f"\x00{len(codes) - 1}\x00"

        s = re.sub(r"(`+)(.+?)\1", keep, s)
        s = esc(s).replace("&#x27;", "'")
        s = re.sub(r"!\[([^\]]*)\]\(([^)\s]+)\)", lambda m: f'<img src="{esc(self.link(html.unescape(m.group(2))))}" alt="{m.group(1)}" loading="lazy">', s)
        s = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", lambda m: f'<a href="{esc(self.link(html.unescape(m.group(2))))}">{m.group(1)}</a>', s)
        s = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", s)
        s = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", s)
        s = re.sub(r"(?<![\"'=/])\b(https?://[^\s<)]+[^\s<).,;:])", r'<a href="\1">\1</a>', s)
        return re.sub(r"\x00(\d+)\x00", lambda m: codes[int(m.group(1))], s)

    def render(self, text):
        lines = text.replace("\r\n", "\n").split("\n")
        out, i, n = [], 0, len(lines)
        para = []

        def flush():
            if para:
                out.append(f"<p>{self.inline(' '.join(x.strip() for x in para))}</p>")
                para.clear()

        while i < n:
            line = lines[i]
            s = line.strip()
            if s.startswith("```"):
                flush()
                lang = s[3:].strip()
                j = i + 1
                while j < n and not lines[j].strip().startswith("```"):
                    j += 1
                code = "\n".join(lines[i + 1:j])
                body = highlight(code) if lang in ("", "fledge", "fdg", "wrong", "right") and looks_fledge(code) else esc(code)
                label = {"wrong": "Wrong", "right": "Right"}.get(lang)
                cls = f' class="{lang}"' if label else ""
                out.append((f'<div class="label {lang}">{label}</div>' if label else "") + f"<pre{cls}><code>{body}</code></pre>")
                i = j + 1
                continue
            if s.startswith("<!--"):
                flush()
                while i < n and "-->" not in lines[i]:
                    i += 1
                i += 1
                continue
            if s.startswith("<") and not s.startswith("<http"):
                flush()  # raw HTML (the logo of README.md): left out
                i += 1
                continue
            m = re.match(r"(#{1,6})\s+(.*)", s)
            if m:
                flush()
                lvl, t = len(m.group(1)), m.group(2).strip()
                hid = slug(t)
                k, used = 2, {h[1] for h in self.heads}
                while hid in used:
                    hid = f"{slug(t)}-{k}"
                    k += 1
                self.heads.append((lvl, hid, t))
                out.append(f'<h{lvl} id="{hid}">{self.inline(t)} <a class="anchor" href="#{hid}" aria-label="Link to this section">#</a></h{lvl}>')
                i += 1
                continue
            if s.startswith("|") and i + 1 < n and re.match(r"^\s*\|[\s:|-]+\|\s*$", lines[i + 1]):
                flush()
                cells = lambda r: [c.strip() for c in r.strip().strip("|").split("|")]
                aligns = ["right" if c.endswith(":") else "" for c in cells(lines[i + 1])]
                head = cells(line)
                rows = []
                j = i + 2
                while j < n and lines[j].strip().startswith("|"):
                    rows.append(cells(lines[j]))
                    j += 1
                td = lambda tag, c, a: f'<{tag}{" class=num" if a else ""}>{self.inline(c)}</{tag}>'
                t = "<thead><tr>" + "".join(td("th", c, aligns[k] if k < len(aligns) else "") for k, c in enumerate(head)) + "</tr></thead><tbody>"
                for r in rows:
                    t += "<tr>" + "".join(td("td", c, aligns[k] if k < len(aligns) else "") for k, c in enumerate(r)) + "</tr>"
                out.append(f'<div class="table"><table>{t}</tbody></table></div>')
                i = j
                continue
            m = re.match(r"(\s*)([-*]|\d+\.)\s+(.*)", line)
            if m and (not para or not line.startswith(" ")):
                flush()
                ordered = m.group(2)[0].isdigit()
                items, j = [], i
                while j < n:
                    mm = re.match(r"(\s*)([-*]|\d+\.)\s+(.*)", lines[j])
                    if mm and len(mm.group(1)) == len(m.group(1)):
                        items.append([mm.group(3)])
                        j += 1
                    elif lines[j].startswith("  ") and lines[j].strip() and items and not lines[j].strip().startswith("```"):
                        items[-1].append(lines[j].strip())
                        j += 1
                    else:
                        break
                tag = "ol" if ordered else "ul"
                out.append(f"<{tag}>" + "".join(f"<li>{self.inline(' '.join(it))}</li>" for it in items) + f"</{tag}>")
                i = j
                continue
            if not s:
                flush()
                i += 1
                continue
            if s.startswith(">"):
                flush()
                q = []
                while i < n and lines[i].strip().startswith(">"):
                    q.append(lines[i].strip()[1:].strip())
                    i += 1
                out.append(f"<blockquote><p>{self.inline(' '.join(q))}</p></blockquote>")
                continue
            para.append(line)
            i += 1
        flush()
        return "\n".join(out)


def mode_of(code):
    """What /play does with an example: Run, or Test for tests alone. A script (spec/short.md) has no `fn main`."""
    return "test" if re.search(r'^test "', code, re.M) and not re.search(r"^fn main\(", code, re.M) else "run"


# ---- the site ----

class Site:
    def __init__(self, out, wasm):
        self.out, self.wasm = out, wasm
        self.index = []  # search entries: {t: title, u: url from the root, k: kind, d: words}
        self.pages = {}  # url from the root -> True, for the link check of tests/site.sh
        self.modules = sorted(f[:-3] for f in os.listdir(os.path.join(ROOT, "spec/modules")) if f.endswith(".md") and f != "README.md")
        self.topics = sorted(f[:-3] for f in os.listdir(os.path.join(ROOT, "spec")) if f.endswith(".md") and f != "codes.md")
        # what is experimental in 1.x: only the tables of spec/stability.md say it
        self.experimental = set(re.findall(r"^\| `(\w+)` \| experimental \|", read("spec/stability.md"), re.M))
        self.froms = sorted(f[:-3] for f in os.listdir(os.path.join(ROOT, "spec/from")) if f.endswith(".md"))
        # the packages of algorithms in packages/, all experimental
        self.packages = sorted(d for d in os.listdir(os.path.join(ROOT, "packages")) if os.path.isfile(os.path.join(ROOT, "packages", d, "README.md")))
        self.codes = self.split_codes(read("spec/codes.md"))
        there = os.path.join(ROOT, "bench/README.md")
        self.tables = "bench/README.md" if os.path.isfile(there) and "<!-- chart: " in open(there, encoding="utf-8").read() else "README.md"
        self.bench_url = "bench/index.html" if os.path.isfile(os.path.join(ROOT, "bench/summary.json")) else "benchmarks/index.html"
        self.version = re.search(r'^version = "([^"]+)"', read("Cargo.toml"), re.M).group(1)

    # where a repo file shows up on the site; None: on GitHub
    def page_of(self, path):
        path = os.path.normpath(path).replace(os.sep, "/")
        if path == "SPEC.md":
            return "docs/spec.html"
        m = re.fullmatch(r"spec/modules/(\w+)\.md", path)
        if m and m.group(1) in self.modules:
            return f"docs/modules/{m.group(1)}.html"
        if path == "spec/modules/README.md":
            return "docs/modules/index.html"
        m = re.fullmatch(r"spec/from/(\w+)\.md", path)
        if m and m.group(1) in self.froms:
            return f"docs/from/{m.group(1)}.html"
        if path == "spec/codes.md":
            return "docs/codes/index.html"
        if path == "packages/README.md":
            return "docs/packages/index.html"
        m = re.fullmatch(r"packages/(\w+)/README\.md", path)
        if m and m.group(1) in self.packages:
            return f"docs/packages/{m.group(1)}.html"
        m = re.fullmatch(r"spec/(\w+)\.md", path)
        if m and m.group(1) in self.topics:
            return f"docs/{m.group(1)}.html"
        return None

    def label(self, here):
        """The label of an experimental part, linked to the list of what is stable."""
        return f'<p class="exp-line"><a class="exp" href="{"../" * here.count("/")}docs/stability.html">Experimental in 1.0</a></p>'

    def spec_text(self, path):
        """A page of spec/ without its own marks of an experimental part: the label says it."""
        text = re.sub(r"^(# .*?) \(EXPERIMENTAL\)$", r"\1", read(path), count=1, flags=re.M)
        return re.sub(r"\A(# .*\n\n)" + re.escape(MARKER) + r"\n\n?", r"\1", text)

    def linker(self, here, src_dir):
        """Maps a link in a Markdown file in folder `src_dir` to a URL relative to page `here`."""
        up = "../" * here.count("/")

        def link(u):
            if re.match(r"^[a-z]+:", u) or u.startswith("#"):
                return u
            path, _, frag = u.partition("#")
            full = os.path.normpath(os.path.join(src_dir, path)).replace(os.sep, "/")
            if full == self.tables and (frag or full != "README.md"):
                return up + "benchmarks/index.html" + ("#" + frag if frag else "")
            if full == "README.md" and frag:
                return up + ("benchmarks/index.html#" + frag if frag else "index.html")
            p = self.page_of(full)
            if p:
                return up + p + ("#" + frag if frag else "")
            if full.startswith("bench/charts/") and full.endswith(".svg"):
                self.copy(full, "benchmarks/charts/" + os.path.basename(full))
                return up + "benchmarks/charts/" + os.path.basename(full)
            if os.path.isdir(os.path.join(ROOT, full)):
                return REPO + "/tree/main/" + full
            return SRC + full + ("#" + frag if frag else "")

        return link

    def copy(self, src, dst):
        d = os.path.join(self.out, dst)
        os.makedirs(os.path.dirname(d), exist_ok=True)
        shutil.copyfile(os.path.join(ROOT, src), d)

    def write(self, url, text):
        p = os.path.join(self.out, url)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(text)
        if url.endswith(".html"):
            self.pages[url] = True

    def layout(self, url, title, body, section="", side="", extra_head="", scripts=""):
        up = "../" * url.count("/")
        nav = [("docs/index.html", "Docs", "docs"), ("play/index.html", "Play", "play"), (self.bench_url, "Benchmarks", "bench")]
        links = "".join(f'<a href="{up}{u}"{" aria-current=page" if section == s else ""}>{t}</a>' for u, t, s in nav)
        full = "Fledge" if title == "Fledge" else f"{title} - Fledge"
        side_html = f'<nav class="side" aria-label="On this site">{side}</nav>' if side else ""
        return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{esc(full)}</title>
<meta name="description" content="Fledge: a small compiled language designed for AI coding agents.">
<meta name="color-scheme" content="light dark">
<link rel="icon" href="{up}assets/fledge-icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="{up}assets/style.css">
{extra_head}</head>
<body data-root="{up}">
<a class="skip" href="#main">Skip to content</a>
<header class="top">
<a class="brand" href="{up}index.html"><img src="{up}assets/fledge-mark.svg" alt="" width="28" height="28"><span>Fledge</span></a>
<nav class="main" aria-label="Main">{links}<a href="{REPO}">GitHub</a></nav>
<form class="search" role="search" action="{up}docs/search.html">
<label for="q" class="sr">Search the docs</label>
<input id="q" name="q" type="search" placeholder="Search docs" autocomplete="off" aria-controls="results">
<div id="results" class="results" role="listbox" hidden></div>
</form>
</header>
{f'<p class="preview" role="note"><strong>Preview.</strong> Fledge 1.0 is not released yet: the language, the modules and the numbers here follow the <code>main</code> branch and can still change.</p>' if PREVIEW else ""}
<div class="wrap{' with-side' if side else ''}">
{side_html}
<main id="main">
{body}
</main>
</div>
<footer><p>Fledge {esc(self.version)}{" preview" if PREVIEW else ""} · <a href="{REPO}">Source on GitHub</a> · MIT license · This site has no cookies and no tracking.</p></footer>
<script src="{up}assets/search.js" defer></script>
{scripts}</body>
</html>
"""

    def add(self, title, url, kind, words=""):
        self.index.append({"t": title, "u": url, "k": kind, "d": re.sub(r"\s+", " ", words).strip()[:300]})

    def doc_side(self, here):
        up = "../" * here.count("/")
        # the label of each entry is for the mouse: for the keyboard the same link is on the page itself
        exp = lambda t: f'<a class="exp" href="{up}docs/stability.html" tabindex="-1" title="Experimental in 1.0">experimental</a>' if t in self.experimental else ""
        a = lambda u, t: f'<li><a href="{up}{u}"{" aria-current=page" if u == here else ""}>{esc(t)}</a>{exp(t)}</li>'
        s = "<h2>Language</h2><ul>" + a("docs/spec.html", "Reference (SPEC.md)") + "".join(a(f"docs/{t}.html", t) for t in self.topics) + "</ul>"
        s += "<h2>Standard modules</h2><ul>" + a("docs/modules/index.html", "Overview") + "".join(a(f"docs/modules/{m}.html", m) for m in self.modules) + "</ul>"
        s += "<h2>Packages of algorithms</h2><ul>" + a("docs/packages/index.html", "Overview") + "".join(a(f"docs/packages/{p}.html", p) for p in self.packages) + "</ul>"
        s += "<h2>Errors</h2><ul>" + a("docs/codes/index.html", "Error codes") + "</ul>"
        s += "<h2>Coming from</h2><ul>" + "".join(a(f"docs/from/{f}.html", f) for f in self.froms) + "</ul>"
        return s

    def md_page(self, url, src, title=None, kind="topic", extra="", before=""):
        text = self.spec_text(src)
        md = Md(self.linker(url, os.path.dirname(src)))
        body = md.render(text)
        if kind in ("topic", "module") and os.path.basename(src)[:-3] in self.experimental:
            before = self.label(url) + before
        t = title or (md.heads[0][2] if md.heads else src)
        t = re.sub(r"`", "", t)
        edit = f'<p class="src">Source: <a href="{SRC}{src}">{src}</a></p>'
        self.write(url, self.layout(url, t, before + body + extra + edit, "docs", self.doc_side(url)))
        self.add(t, url, kind, " ".join(h[2] for h in md.heads[1:]) + " " + re.sub(r"```.*?```", " ", text, flags=re.S)[:200])
        for lvl, hid, ht in md.heads[1:]:
            if lvl <= 3:
                self.add(re.sub(r"`", "", ht), f"{url}#{hid}", f"{kind}: {t.split(':')[0]}")
        return md

    # ---- docs ----

    def split_codes(self, text):
        codes = []
        parts = re.split(r"^## (FDG\d{4}) (.*)$", text, flags=re.M)
        for k in range(1, len(parts), 3):
            codes.append((parts[k], parts[k + 1].strip(), parts[k + 2].strip()))
        return codes

    def signatures(self, name):
        """Public declarations of std/NAME.fdg with the comment above each: (kind, text, comment, line)."""
        lines = read(f"std/{name}.fdg").split("\n")
        out = []
        for i, l in enumerate(lines):
            m = re.match(r"(fn|struct|enum|const)\s+([A-Za-z]\w*)", l)
            if not m or m.group(2).startswith("_"):
                continue
            text = l.rstrip()
            if m.group(1) == "fn":
                text = text.rstrip("{").rstrip()
            elif m.group(1) == "struct":
                text = text.split("{")[0].rstrip()
            elif m.group(1) == "enum" and len(text) > 140:
                text = text[:137] + "..."
            doc, j = [], i - 1
            while j >= 0 and lines[j].startswith("//"):
                doc.insert(0, lines[j][2:].strip())
                j -= 1
            out.append((m.group(1), m.group(2), text, " ".join(doc), i + 1))
        return out

    def docs(self):
        # the reference and topics
        self.md_page("docs/spec.html", "SPEC.md", "Language reference", "reference")
        for t in self.topics:
            self.md_page(f"docs/{t}.html", f"spec/{t}.md", kind="topic")
        for f in self.froms:
            self.md_page(f"docs/from/{f}.html", f"spec/from/{f}.md", kind="from")
        # modules
        self.md_page("docs/modules/index.html", "spec/modules/README.md", "Standard modules", "modules")
        for m in self.modules:
            url = f"docs/modules/{m}.html"
            sigs = self.signatures(m) if os.path.exists(os.path.join(ROOT, f"std/{m}.fdg")) else []
            rows = ""
            many = len(sigs) if len(sigs) > 400 else 0  # vk, generated from a registry: megabytes of signatures
            if many:
                sigs = []
            for kind, nm, text, doc, line in sigs:
                rows += f'<li id="{kind}-{esc(nm)}"><pre><code>{highlight(text)}</code></pre>' + (f"<p>{esc(doc)}</p>" if doc else "") + f'<a class="line" href="{SRC}std/{m}.fdg#L{line}">std/{m}.fdg:{line}</a></li>'
            files = f'<a href="{SRC}std/{m}.fdg">std/{m}.fdg</a>' + (f', <a href="{SRC}std/{m}.c">std/{m}.c</a>' if os.path.exists(os.path.join(ROOT, f"std/{m}.c")) else "")
            extra = f'<h2 id="declarations">Declarations <a class="anchor" href="#declarations" aria-label="Link to this section">#</a></h2><p>Generated from {files}: every function, struct and enum of the public file (the page above lists what is meant to be used; the rest of the module is in its <code>internal/</code> folder).</p><ul class="sigs">{rows}</ul>' if rows else ""
            if many:
                extra = f'<h2 id="declarations">Declarations</h2><p>{many} generated declarations, in {files}.</p>'
            note = f'<p class="note">Not in the <a href="../../play/index.html">playground</a> or in wasm32 builds.</p>' if m in NO_WASM else ""
            md = self.md_page(url, f"spec/modules/{m}.md", kind="module", extra=extra, before=note)
            # the module under its own name too, so that a search for `json` finds it first
            self.index[-1 - len([h for h in md.heads[1:] if h[0] <= 3])]["t"] = f"{m}: " + re.sub(r"^\w+:\s*", "", re.sub(r"`", "", md.heads[0][2])) if md.heads else m
            for kind, nm, text, doc, line in sigs:
                self.add(f"{m}.{nm}" if kind == "fn" else f"{m}.{nm} ({kind})", f"{url}#{kind}-{nm}", f"module {m}", text + " " + doc)
        # packages of algorithms: experimental, each with its README
        self.md_page("docs/packages/index.html", "packages/README.md", "Packages of algorithms", "packages", before=self.label("docs/packages/index.html"))
        for p in self.packages:
            u = f"docs/packages/{p}.html"
            self.md_page(u, f"packages/{p}/README.md", kind="package", before=self.label(u))
        # error codes
        items = ""
        for code, title, body in self.codes:
            url = f"docs/codes/{code}.html"
            md = Md(self.linker(url, "spec"))
            content = md.render(body)
            kind = {"0": "compile error", "1": "runtime error", "2": "warning"}[code[3]]
            fix = re.search(r"fledge fix: (\w+)", body)
            page = f'<p class="kicker">{kind}</p><h1>{code} {esc(title)}</h1>{content}<p>The same text: <code>fledge explain {code}</code>.</p><p class="src">Source: <a href="{SRC}spec/codes.md">spec/codes.md</a></p>'
            self.write(url, self.layout(url, f"{code} {title}", page, "docs", self.doc_side(url)))
            self.add(f"{code} {title}", url, kind, re.sub(r"```.*?```", " ", body, flags=re.S))
            items += f'<li><a href="{code}.html"><code>{code}</code> {esc(title)}</a> <span class="tag">{kind}{", fledge fix" if fix and fix.group(1) == "yes" else ""}</span></li>'
        intro = Md(self.linker("docs/codes/index.html", "spec")).render(read("spec/codes.md").split("\n## FDG")[0])
        self.write("docs/codes/index.html", self.layout("docs/codes/index.html", "Error codes", intro + f'<ul class="codes">{items}</ul><p class="src">Source: <a href="{SRC}spec/codes.md">spec/codes.md</a></p>', "docs", self.doc_side("docs/codes/index.html")))
        self.add("Error codes", "docs/codes/index.html", "errors", "FDG0xxx compile errors FDG1xxx runtime errors FDG2xxx warnings fledge explain")
        # the start page of the docs
        sec = lambda t, lis: f"<section><h2>{t}</h2><ul class=cards>{lis}</ul></section>"
        first = lambda path: re.sub(r"^#.*\n+", "", self.spec_text(path)).strip().split("\n\n")[0].replace("\n", " ")
        exp = lambda t: ' <em class="exp">Experimental in 1.0</em>' if t in self.experimental else ""
        li = lambda u, t, d: f'<li><a href="{u}"><strong>{esc(t)}{exp(t)}</strong><span>{self.plain(d)}</span></a></li>'
        body = "<h1>Documentation</h1><p>The language reference, the topics and the standard modules of Fledge, generated from the repository: <code>fledge spec NAME</code> prints the same pages. Press <kbd>/</kbd> to search.</p>"
        body += '<p class="note"><a href="stability.html"><strong>What is stable in 1.0</strong></a>: the core of the language; a program that uses only stable parts works on every 1.x release. Parts with the label <a class="exp" href="stability.html">Experimental in 1.0</a> may still change in 1.x.</p>'
        body += sec("Language", li("spec.html", "Language reference", "The whole language on one page: SPEC.md, what `fledge spec` prints.") + "".join(li(f"{t}.html", t, first(f"spec/{t}.md")) for t in self.topics))
        body += sec("Standard modules", li("modules/index.html", "Overview", "What each module is for. In 1.0 they are experimental.") + "".join(li(f"modules/{m}.html", m, first(f"spec/modules/{m}.md")) for m in self.modules))
        pk = lambda path: re.sub(r"^#.*\n+", "", read(path)).strip().split("\n\n")[0].replace("\n", " ")
        body += sec("Packages of algorithms", li("packages/index.html", "Overview", "Written in Fledge alone, experimental in 1.0: grids, noise, graphs, geometry, spatial indexes, planning, linear algebra.") + "".join(li(f"packages/{p}.html", p, pk(f"packages/{p}/README.md")) for p in self.packages))
        body += sec("Errors", li("codes/index.html", "Error codes", f"All {len(self.codes)} codes: what each means, a wrong and a right example. `fledge explain CODE`."))
        body += sec("Coming from another language", "".join(li(f"from/{f}.html", f, first(f"spec/from/{f}.md")) for f in self.froms))
        self.write("docs/index.html", self.layout("docs/index.html", "Documentation", body, "docs", self.doc_side("docs/index.html")))
        self.add("Documentation", "docs/index.html", "docs", "reference topics modules errors")
        # the search page (for a search without JavaScript the box still goes here)
        self.write("docs/search.html", self.layout("docs/search.html", "Search", '<h1>Search</h1><p id="search-status">Type in the box at the top. Search needs JavaScript; the <a href="index.html">list of pages</a> works without it.</p><ul id="search-page" class="found"></ul>', "docs", self.doc_side("docs/search.html")))

    def plain(self, s):
        s = re.sub(r"`([^`]*)`", r"<code>\1</code>", esc(s).replace("&#x27;", "'"))
        s = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", s)
        return re.sub(r"\*\*?([^*]+)\*\*?", r"\1", s)[:220]

    # ---- benchmarks ----

    def current_numbers(self, text):
        """The benchmark sections without the numbers that don't hold for this version: the table of an older Fledge
        and those of the real shaders, whose ports were corrected and are being measured again."""
        text = re.sub(r"\*\*The numbers below are older.*?(?=\nFlagship:)", "", text, flags=re.S)
        text = re.sub(r"<!-- real shaders -->.*?<!-- /real shaders -->\n*", "", text, flags=re.S)
        return text

    def benchmarks(self):
        src = self.tables
        readme = read(src)
        start = max(readme.find("\n## "), 0) if src != "README.md" else readme.find("\n## Benchmarks")
        end = readme.find("\n## Status")
        part = self.current_numbers(readme[start:end if end > 0 else len(readme)])
        url = "benchmarks/index.html"
        md = Md(self.linker(url, os.path.dirname(src)))
        body = md.render(part)
        title = "All benchmark tables" if self.bench_url != url else "Benchmarks"
        toc = "<h2>Sections</h2><ul>" + "".join(f'<li><a href="#{h}">{esc(re.sub("`", "", t))}</a></li>' for l, h, t in md.heads if l == 2) + "</ul>"
        body = f'<h1>{title}</h1><p>From <a href="{SRC}{src}">{src}</a>; <code>python3 bench/run.py</code> measures them again. Machine and date are given with each table.</p>' + body.replace('<h2 id="benchmarks">', '<h2 id="benchmarks" class="sr">', 1)
        self.write(url, self.layout(url, title, body, "bench", toc))
        self.add(title, url, "benchmarks", " ".join(h[2] for h in md.heads))

    def bench(self):
        """/bench: the charts of bench/summary.json, which holds every number shown there."""
        url = "bench/index.html"
        if self.bench_url != url:
            return
        body = bench_page.page(json.loads(read("bench/summary.json")), lambda path: SRC + path, "../benchmarks/index.html")
        self.copy("tools/site/bench.js", "bench/bench.js")
        self.write(url, self.layout(url, "Benchmarks", body, "bench", scripts='<script type="module" src="bench.js"></script>\n'))
        self.add("Benchmarks", url, "benchmarks", "charts cpu gpu memory tokens compilers interpreters")

    # ---- the playground ----

    def examples(self):
        """Examples of /play: hello world, the programs in README.md, then tools/site/examples/*.fdg."""
        ex = [{"name": "Hello, world", "mode": "run", "code": 'print("Hello, world!")\n'}]
        readme = read("README.md")
        n = 0
        for m in re.finditer(r"```(?:fledge|fdg)?\n(.*?)```", readme, re.S):
            code = m.group(1)
            if not looks_fledge(code) or "fledge " in code:
                continue
            n += 1
            ex.append({"name": f"From the README{'' if n == 1 else f' ({n})'}", "mode": mode_of(code), "code": code})
        d = os.path.join(SITE, "examples")
        for f in sorted(os.listdir(d)):
            if f.endswith(".fdg"):
                code = open(os.path.join(d, f), encoding="utf-8").read()
                first = code.split("\n")[0]
                name = first[2:].strip() if first.startswith("//") else f[:-4]
                ex.append({"name": name, "mode": mode_of(code), "code": code, "file": f})
        return ex

    def play(self):
        ex = self.examples()
        self.write("play/examples.json", json.dumps(ex, ensure_ascii=False, indent=0))
        glue = read("src/wasm_glue.mjs").replace("PROGRAM.wasm", "fledge-play.wasm")
        self.write("play/fledge-play.mjs", glue)
        for f in ("play.js", "worker.js"):
            self.copy(f"tools/site/{f}", f"play/{f}")
        size = ""
        if self.wasm:
            shutil.copyfile(self.wasm, os.path.join(self.out, "play/fledge-play.wasm"))
            with open(self.wasm, "rb") as f:
                data = f.read()
            compressed = len(gzip.compress(data, compresslevel=6))
            size = f" The first action loads WebAssembly (about {compressed / 1e6:.1f} MB with gzip, {len(data) / 1e6:.1f} MB unpacked)."
        opts = "".join(f'<option value="{k}">{esc(e["name"])}</option>' for k, e in enumerate(ex))
        missing = ", ".join(f"<code>{m}</code>" for m in NO_WASM)
        body = f"""<h1>Playground</h1>
<p class="lead">Run, test, check and format Fledge in your browser. Your code stays on this device.{size}</p>
<div class="play" id="play" data-wasm="{'fledge-play.wasm' if self.wasm else ''}">
<div class="bar">
<label for="example">Example</label>
<select id="example">{opts}</select>
<span class="grow"></span>
<button id="run" type="button" class="primary" title="Ctrl+Enter">Run</button>
<button id="test" type="button">Test</button>
<button id="check" type="button">Check</button>
<button id="fmt" type="button">Format</button>
<button id="stop" type="button" hidden>Stop</button>
</div>
<label for="code" class="sr">Program</label>
<textarea id="code" spellcheck="false" autocapitalize="off" autocomplete="off" rows="14"></textarea>
<div class="out-head"><span>Output</span><span id="status" role="status" aria-live="polite"></span></div>
<pre id="out" class="out" tabindex="0" aria-label="Output"></pre>
</div>
<noscript><p class="note">The playground needs JavaScript and WebAssembly.</p></noscript>
<h2>What runs here</h2>
<ul>
<li><strong>Mode:</strong> the interpreter (bytecode VM and closures) of <code>fledge run --interpret</code>, with the same checker, error JSON and runtime as the <code>fledge</code> command. It is slower than <code>fledge run</code>, which compiles to machine code with Cranelift, and than <code>fledge build --release</code>.</li>
<li><strong>Run</strong> calls <code>main</code>, or runs the statements of a script, <strong>Test</strong> runs the <code>test</code> blocks, <strong>Check</strong> prints what <code>fledge check</code> prints, <strong>Format</strong> is <code>fledge fmt</code>.</li>
<li><strong>Not available in the browser:</strong> the modules {missing} (they need sockets, processes, threads, terminals, devices or native libraries); <code>extern fn</code> and <code>link</code> (no C here); <code>spawn</code> (one thread; <code>parallel</code> runs its parts one after the other).</li>
<li>No files (<code>fs</code> finds no folders), no network, no environment variables, no standard input. Output appears when the program ends or fills the buffer.</li>
<li>A program that loops forever: press <strong>Stop</strong>. The code you write is kept in this tab only (sessionStorage).</li>
</ul>
<p>To run everything, <a href="../index.html#install">install Fledge</a>.</p>"""
        url = "play/index.html"
        self.write(url, self.layout(url, "Playground", body, "play", scripts='<script type="module" src="play.js"></script>\n'))
        self.add("Playground", url, "play", "run Fledge in the browser interpreter wasm")

    # ---- the start page ----

    def install(self):
        readme = read("README.md")
        found = []
        for m in re.finditer(r"^(curl [^\n]*install\.sh[^\n]*|irm [^\n]*install\.ps1[^\n]*)$", readme, re.M):
            found.append(("Windows (PowerShell)" if m.group(1).startswith("irm") else "macOS and Linux", m.group(1).strip()))
        return found or INSTALL

    def landing(self):
        readme = read("README.md")
        tagline = re.search(r"^# Fledge\n+(.+)$", readme, re.M).group(1).strip()
        sample = re.search(r"```\n(struct Item.*?)```", readme, re.S)
        sample = sample.group(1) if sample else ""
        # the first points of "What it has", each with its wrapped lines
        points = [(a, " ".join(b.split())) for a, b in re.findall(r"^- \*\*(.+?)\*\*(.+(?:\n  .+)*)$", readme, re.M)][:8]
        pts = "".join(f"<li><strong>{esc(a)}</strong>{'' if b[0] in ',:.' else ' '}{Md(self.linker('index.html', '')).inline(b)}</li>" for a, b in points)
        inst = "".join(f'<div class="install"><h3>{esc(t)}</h3><pre><code>{esc(c)}</code></pre></div>' for t, c in self.install())
        early = f"""<p class="note"><strong>No version is released yet</strong>, so the installers below have nothing to download until 1.0 is out. Until then build Fledge from source (Rust and a C compiler):</p>
<pre><code>git clone {REPO}
cd fledge && cargo build --release    # target/release/fledge</code></pre>
<p>From 1.0 on:</p>
""" if PREVIEW else ""
        body = f"""<section class="hero">
<picture><source media="(prefers-color-scheme: dark)" srcset="assets/fledge-logo-white.svg"><img src="assets/fledge-logo.svg" alt="Fledge" width="320" height="96" class="logo"></picture>
<p class="lead">{esc(tagline)}</p>
<p class="actions"><a class="button primary" href="play/index.html">Try it in the browser</a> <a class="button" href="#install">Install</a> <a class="button" href="docs/index.html">Read the docs</a></p>
</section>
<div class="two">
<div><pre class="sample"><code>{highlight(sample)}</code></pre></div>
<ul class="points">{pts}</ul>
</div>
<section id="install">
<h2>Install</h2>
{early}{inst}
<p>The installers put <code>fledge</code> in <code>~/.fledge/bin</code> (<code>%USERPROFILE%\\.fledge\\bin</code> on Windows) and check the SHA-256 of the download. Or take an archive from <a href="{REPO}/releases">GitHub releases</a>: <code>fledge</code> is one file. <code>check</code>, <code>fix</code>, <code>test</code> and <code>run</code> need nothing else; <code>fledge build</code> uses clang or gcc (MinGW-w64 gcc on Windows).</p>
<pre><code>fledge run hello.fdg       # check, compile in memory, run
fledge test hello.fdg      # the test blocks, as JSON
fledge spec                # the whole language, for you or your agent</code></pre>
</section>
<section>
<h2>Next</h2>
<p>Run <code>fledge add slug</code> to turn titles into URL labels.
The <a href="https://chromealex.github.io/fledge-index/">public index</a> also has
independent versions of HTML, URL, fixed-point and vector modules.
The <a href="docs/packages.html">package guide</a> shows how to lock versions and build offline.</p>
<ul class="cards">
<li><a href="docs/spec.html"><strong>Language reference</strong><span>The whole language on one page, as <code>fledge spec</code> prints it.</span></a></li>
<li><a href="docs/modules/index.html"><strong>Standard modules</strong><span>{len(self.modules)} modules: json, regex, http, sqlite, time and more, each on one page.</span></a></li>
<li><a href="docs/codes/index.html"><strong>Error codes</strong><span>{len(self.codes)} codes, each with a wrong and a right example and a fix.</span></a></li>
<li><a href="{self.bench_url}"><strong>Benchmarks</strong><span>Against C, C++, Rust and the usual scripting runtimes, with machine and date.</span></a></li>
<li><a href="play/index.html"><strong>Playground</strong><span>The interpreter in WebAssembly: run the examples without installing anything.</span></a></li>
<li><a href="{REPO}"><strong>GitHub</strong><span>Source, issues and releases. MIT license.</span></a></li>
</ul>
</section>"""
        self.write("index.html", self.layout("index.html", "Fledge", body))
        self.add("Install Fledge", "index.html#install", "start", "install.sh install.ps1 curl irm homebrew releases")

    def build(self):
        if os.path.isdir(self.out):
            shutil.rmtree(self.out)
        os.makedirs(self.out)
        for f in ("style.css", "search.js"):
            self.copy(f"tools/site/{f}", f"assets/{f}")
        for f in ("fledge-logo.svg", "fledge-logo-white.svg", "fledge-mark.svg", "fledge-icon.svg"):
            self.copy(f"assets/logo/{f}", f"assets/{f}")
        self.write(".nojekyll", "")
        self.docs()
        self.benchmarks()
        self.bench()
        self.play()
        self.landing()
        self.write("docs/search.json", json.dumps(self.index, ensure_ascii=False, separators=(",", ":")))
        # GitHub Pages shows it for any missing path: links from the root of the project site
        self.write("404.html", self.layout("404.html", "Not found", '<h1>Not found</h1><p>No page here. Try the <a href="docs/index.html">docs</a> or the search box.</p>', extra_head='<base href="/fledge/">\n'))


def main():
    args = sys.argv[1:]
    if not args or args[0].startswith("-"):
        sys.exit(__doc__)
    wasm = None
    if "--wasm" in args:
        k = args.index("--wasm")
        wasm = args[k + 1]
        del args[k:k + 2]
    s = Site(os.path.abspath(args[0]), wasm)
    s.build()
    print(f"site: {len(s.pages)} pages, {len(s.index)} search entries -> {args[0]}")


if __name__ == "__main__":
    main()
