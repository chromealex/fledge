"""Checks a built site (tools/site.py): every internal link and image leads to a file (and to an id there, for
#fragments), and the search index covers every standard module and every FDG code. Usage: check.py DIR ROOT"""
import html.parser
import json
import os
import re
import sys
from urllib.parse import urldefrag, unquote

site, root = sys.argv[1], sys.argv[2]
bad = []


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.links, self.ids = [], set()

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if "id" in a:
            self.ids.add(a["id"])
        for k in ("href", "src", "srcset"):
            if k in a and a[k] is not None and not (tag == "form"):
                self.links.append(a[k])


pages = {}
for d, _, fs in os.walk(site):
    for f in fs:
        if f.endswith(".html"):
            p = os.path.join(d, f)
            pg = Page()
            pg.feed(open(p, encoding="utf-8").read())
            pages[os.path.relpath(p, site)] = pg
for rel, pg in pages.items():
    if rel == "404.html":
        continue  # links from the root of the site, wherever it is shown
    for link in pg.links:
        if re.match(r"^(https?:|mailto:|data:)", link):
            continue
        url, frag = urldefrag(link)
        target = os.path.normpath(os.path.join(os.path.dirname(rel), unquote(url))) if url else rel
        full = os.path.join(site, target)
        if os.path.isdir(full):
            target = os.path.join(target, "index.html")
            full = os.path.join(site, target)
        if not os.path.isfile(full):
            bad.append(f"{rel}: broken link {link}")
        elif frag and target.endswith(".html") and frag not in pages[os.path.normpath(target)].ids:
            bad.append(f"{rel}: no id #{frag} in {target}")

# numbers that were withdrawn must not come back through README.md or a spec page
preview = re.search(r"^PREVIEW = True", open(os.path.join(root, "tools/site.py"), encoding="utf-8").read(), re.M)
for rel in pages:
    text = open(os.path.join(site, rel), encoding="utf-8").read()
    for w in ("1040/1040", "older Fledge", "numbers below are older", "real-shaders-gpu-time", "real-shaders-compile-time"):
        if w in text:
            bad.append(f"{rel}: withdrawn numbers ({w})")
    if preview and 'class="preview"' not in text:
        bad.append(f"{rel}: not marked as a preview")

# the label "Experimental in 1.0": on a page, in the navigation and on the start page exactly when spec/stability.md
# says experimental; the start page of the docs links to that list
state = dict(re.findall(r"^\| `(\w+)` \| (stable|experimental) \|", open(os.path.join(root, "spec/stability.md"), encoding="utf-8").read(), re.M))
start = open(os.path.join(site, "docs/index.html"), encoding="utf-8").read()
if not re.search(r'<main.*href="stability\.html"', start, re.S):
    bad.append("docs/index.html: no link to stability.html")
for rel in pages:
    m = re.fullmatch(r"docs/(modules/)?(\w+)\.html", rel)
    if not m or m.group(2) not in state:
        continue
    name, link = m.group(2), f"{m.group(1) or ''}{m.group(2)}.html"
    text = open(os.path.join(site, rel), encoding="utf-8").read()
    nav = re.search(rf'<li><a href="[^"]*docs/{re.escape(link)}"[^>]*>[^<]*</a>(.*?)</li>', start)
    card = re.search(rf'<li><a href="{re.escape(link)}"><strong>(.*?)</strong>', start)
    want = state[name] == "experimental"
    for where, has in (("page", 'class="exp-line"' in text), ("navigation", nav and "exp" in nav.group(1)), ("start page", card and "Experimental in 1.0" in card.group(1))):
        if bool(has) != want:
            bad.append(f"{rel}: {where} {'without' if want else 'with'} the label, but spec/stability.md says {state[name]}")
    if "(EXPERIMENTAL)</h1>" in text or "Experimental in 1.0: may change" in text:
        bad.append(f"{rel}: the mark of the Markdown page is shown beside the label")

# The package guide and the public index are separate sites.
if 'href="https://chromealex.github.io/fledge-index/"' not in open(os.path.join(site, "index.html"), encoding="utf-8").read():
    bad.append("index.html: no public package index link")

# /bench shows every value of bench/summary.json, and nothing else
summary = os.path.join(root, "bench/summary.json")
if os.path.isfile(summary):
    text = open(os.path.join(site, "bench/index.html"), encoding="utf-8").read()
    shown = dict(re.findall(r'data-chart="([^"]+)".*?<script type="application/json">(.*?)</script>', text, re.S))
    data = json.load(open(summary, encoding="utf-8"))
    if 'href="#channels"' not in text or 'id="channels"' not in text:
        bad.append("bench/index.html: missing channels tab")
    if 'href="#public"' not in text or 'id="public"' not in text:
        bad.append("bench/index.html: missing public suites")
    expected = sum(any("repeats" in t for t in g["tests"].values()) for g in data["public"])
    if text.count('class="repeat-times"') != expected:
        bad.append("bench/index.html: missing repeat tables")
    cpu_values = [format(s["cpu_ms"], ",.2f") for g in data["public"] for t in g["tests"].values()
                  for s in sorted(t.get("repeats", {}).values(), key=lambda sample: sample["median"])
                  if "cpu_ms" in s]
    shown_cpu = re.findall(r'<td class="num repeat-cpu">([0-9.,]+)</td>', text)
    if sorted(shown_cpu) != sorted(cpu_values):
        bad.append("bench/index.html: wrong median process CPU times")
    for g in data["public"]:
        for t in g["tests"].values():
            if t.get("source") and t["source"] not in text:
                bad.append(f'bench/index.html: missing samples for {t["name"]}')
    for g in [*data["groups"], data["channels"], data["latency"], *data["public"]]:
        for name, run in g.get("thread_runs", {}).items():
            anchor = f'{g["id"]}-threads-{name}'
            if f'id="{anchor}"' not in text or run["date"] not in text:
                bad.append(f"bench/index.html: missing thread counts or date for {anchor}")
            cpu = g["metrics"]["cpu"]
            for lang, times in run["seconds"].items():
                if times.get("28") != cpu["series"][lang][cpu["tests"].index(name)]:
                    bad.append(f"bench/index.html: 28 workers differ from chart for {anchor} {lang}")
        for k, m in g["metrics"].items():
            have = json.loads(shown.pop(f"{g['id']}-{k}", '{"lines": []}').replace("<\\/", "</"))
            if "mode" in g:
                for key, field in (("tests", "name"), ("dates", "date")):
                    if have.get(key) != [g["tests"][task][field] for task in m["tests"]]:
                        bad.append(f"bench/index.html: {g['id']} {k} has wrong {key}")
            if {x["id"]: x["v"] for x in have["lines"]} != m["series"]:
                bad.append(f"bench/index.html: {g['id']} {k} differs from bench/summary.json")
    if shown:
        bad.append(f"bench/index.html: charts that bench/summary.json does not have: {', '.join(shown)}")

index = json.load(open(os.path.join(site, "docs/search.json"), encoding="utf-8"))
urls = {e["u"].split("#")[0] for e in index}
titles = " ".join(e["t"] for e in index)
for e in index:
    if not os.path.isfile(os.path.join(site, e["u"].split("#")[0])):
        bad.append(f"search.json: {e['u']} is not a page")
mods = sorted(f[:-4] for f in os.listdir(os.path.join(root, "std")) if f.endswith(".fdg"))
for m in mods:
    if f"docs/modules/{m}.html" not in urls:
        bad.append(f"search.json: no page of module {m}")
codes = re.findall(r"^## (FDG\d{4})", open(os.path.join(root, "spec/codes.md"), encoding="utf-8").read(), re.M)
for c in codes:
    if f"docs/codes/{c}.html" not in urls or c not in titles:
        bad.append(f"search.json: no entry for {c}")
if len(codes) < 40 or len(mods) < 25:
    bad.append(f"too few codes ({len(codes)}) or modules ({len(mods)})")
for b in bad[:60]:
    print("FAIL", b)
print(f"{len(pages)} pages, {sum(len(p.links) for p in pages.values())} links, {len(index)} search entries, {len(mods)} modules, {len(codes)} codes")
sys.exit(1 if bad else 0)
