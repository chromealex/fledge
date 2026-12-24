#!/usr/bin/env python3
"""Generates a large program shaped like engine code, for compiler scale tests.

    bench/scale/gen.py LINES [OUT] [--lang fdg|c|rs|go] [--plain] [--seed N]

LINES is the size wanted (10k, 100k, 1m are fine); OUT defaults to bench/scale/out/<lang>-<LINES>.
The same arguments always give the same files.

Fledge (full): packages (folders) of modules; each module has structs, enums (with values and without), a
generic struct and generic functions, function values and inline functions, maps, strings, `match`, and
`update` functions that call functions of the modules it uses (a deep call graph bounded by a depth argument).
Some modules use `parallel for`, `spawn`/`wait` or a channel. Each package has an index module that calls the
entry of each of its modules; main uses every index and prints one checksum per package.

--plain, and every other language: the same packages, modules, structs and call graph, with update functions
of only the shapes that all four languages write alike (integer loops, struct arrays, calls), so that compile
times compare like with like. The output of a plain program is the same in every language.
"""
import os
import random
import shutil
import sys

SUBSYS = ["core", "math", "render", "physics", "anim", "audio", "ai", "net", "ecs", "ui", "world", "script", "asset", "input"]
NOUNS = ["mesh", "body", "light", "track", "voice", "agent", "socket", "system", "widget", "chunk", "task", "pack", "pad", "shape",
         "clip", "graph", "pool", "queue", "frame", "layer", "probe", "joint", "path", "zone", "sensor", "camera", "batch", "cache"]
STRUCTS = ["Transform", "Body", "Desc", "State", "Config", "Item", "Stats", "Node", "Slot", "Record"]
MOD = 1000003


class Mod:
    def __init__(s, k, pkg, name, rng):
        s.k, s.pkg, s.name = k, pkg, name
        s.path = f"{SUBSYS[pkg % len(SUBSYS)]}{pkg // len(SUBSYS)}/{name}"
        s.nf = rng.randint(8, 22)  # update functions
        s.structs = rng.sample(STRUCTS, 3)
        s.deps = []
        s.kind = rng.choice(["plain"] * 16 + ["parallel", "spawn", "channel", "mutex"])
        s.shapes = [rng.randrange(8) for _ in range(s.nf)]


def plan(lines, plain, seed):
    rng = random.Random(seed)
    per = 15 if plain else 22  # lines per update function, about
    n = max(4, round(lines / ((76 if plain else 83) + per * 15)))
    per_pkg = 20
    npkg = max(1, (n + per_pkg - 1) // per_pkg)
    mods = []
    for k in range(n):
        pkg = k * npkg // n
        mods.append(Mod(k, pkg, f"{NOUNS[k % len(NOUNS)]}_{k}", rng))
    for m in mods[1:]:
        # a few earlier modules: one of the same package, one nearby, one far (core code used everywhere)
        same = [x for x in mods[max(0, m.k - per_pkg):m.k] if x.pkg == m.pkg]
        cands = []
        if same:
            cands.append(rng.choice(same))
        cands.append(mods[rng.randrange(max(0, m.k - 3 * per_pkg), m.k)])
        cands.append(mods[rng.randrange(0, min(m.k, 40))])
        seen = []
        for c in cands:
            if c not in seen:
                seen.append(c)
        m.deps = seen
    for m in mods:
        if plain:
            m.kind = "plain"
            m.shapes = [rng.choice([0, 1, 7]) for _ in range(m.nf)]
    return mods, npkg


# ------------------------------------------------------------------ Fledge

def fdg_update(m, j, shape, rng, plain):
    """One `update` function: depth bounds the calls into other modules."""
    o = []
    w = o.append
    w(f"fn update{j}(depth: int, seed: long) -> long {{")
    w(f"\tvar acc: long = seed % {MOD} + {j + 1}")
    if shape == 0:
        w(f"\tfor i in 0..{rng.randint(4, 12)} {{")
        w(f"\t\tif (acc + long(i)) % 3 == 0 {{")
        w(f"\t\t\tacc = (acc * 31 + long(i * {rng.randint(2, 9)})) % {MOD}")
        w(f"\t\t}} else {{")
        w(f"\t\t\tacc = (acc + long(i) * {rng.randint(3, 17)} + {m.k % 97}) % {MOD}")
        w(f"\t\t}}")
        w(f"\t}}")
    elif shape == 1:
        s = m.structs[0]
        w(f"\tlet items = make_list({rng.randint(3, 9)}, acc)")
        w(f"\tfor it in items {{")
        w(f"\t\tacc = (acc * 7 + it.id + long(it.count)) % {MOD}")
        w(f"\t}}")
        w(f"\tif len(items) > 2 {{")
        w(f"\t\titems[1].count += {rng.randint(1, 5)}")
        w(f"\t\tacc = (acc + long(items[1].count)) % {MOD}")
        w(f"\t}}")
        if not plain:
            w(f"\tif let hit = find_item(items, acc % 1000) {{")
            w(f"\t\tacc = (acc + long(hit.count)) % {MOD}")
            w(f"\t}}")
    elif shape == 2:
        w(f"\tlet xs = range(0, {rng.randint(5, 14)})")
        w(f"\tlet k = acc % 13")
        w(f"\tlet f: fn(int) -> long = x => long(x) * k + {rng.randint(1, 9)}")
        w(f"\tacc = (acc + sum(map(xs, f)) + long(count(xs, x => x % 3 == {rng.randint(0, 2)}))) % {MOD}")
        w(f"\tlet ys = filter(xs, x => x > {rng.randint(1, 4)})")
        w(f"\tif any(ys, x => x == 7) {{")
        w(f"\t\tacc = (acc + 11) % {MOD}")
        w(f"\t}}")
    elif shape == 3:
        w(f"\tlet m: {{str: int}} = {{}}")
        w(f"\tfor i in 0..{rng.randint(4, 10)} {{")
        w(f"\t\tlet key = $\"k{{i % {rng.randint(2, 5)}}}\"")
        w(f"\t\tm[key] = get(m, key, 0) + i")
        w(f"\t}}")
        w(f"\tfor key in keys(m) {{")
        w(f"\t\tacc = (acc * 3 + long(m[key]) + long(len(key))) % {MOD}")
        w(f"\t}}")
    elif shape == 4:
        w(f"\tlet evs: [Event] = [Spawn({rng.randint(1, 50)}, 1.5), Tick, Hit(\"h{j}\"), Move(make_item(acc))]")
        w(f"\tfor e in evs {{")
        w(f"\t\tacc = (acc + handle(e)) % {MOD}")
        w(f"\t}}")
        w(f"\tlet md = match acc % 3 {{")
        w(f"\t\t0 => Mode.Idle")
        w(f"\t\t1 => Mode.Run")
        w(f"\t\t_ => Mode.Stop")
        w(f"\t}}")
        w(f"\tacc = (acc + mode_cost(md)) % {MOD}")
    elif shape == 5:
        w(f"\tvar p = Pool[long] {{ items: [], cap: {rng.randint(4, 9)} }}")
        w(f"\tfor i in 0..{rng.randint(3, 8)} {{")
        w(f"\t\tpool_add(p, acc + long(i))")
        w(f"\t}}")
        w(f"\tacc = (acc + largest(p.items) + long(len(p.items))) % {MOD}")
        w(f"\tlet names = [\"{m.name}\", \"u{j}\", \"z\"]")
        w(f"\tacc = (acc + long(len(largest(names)))) % {MOD}")
    elif shape == 6:
        w(f"\tvar text = \"\"")
        w(f"\tfor i in 0..{rng.randint(3, 7)} {{")
        w(f"\t\ttext = text + $\"{{i}}:{{acc % 10}};\"")
        w(f"\t}}")
        w(f"\tlet parts = split(text, \";\")")
        w(f"\tacc = (acc + long(len(parts)) * 5 + long(len(text)) + long(parse_n(parts[0]) ?? 0)) % {MOD}")
        w(f"\tlet x = sqrt(f64(acc % 1000) + 1.0) * {rng.randint(2, 9)}.0")
        w(f"\tacc = (acc + long(floor(x))) % {MOD}")
    else:
        w(f"\tvar t = new_state(acc)")
        w(f"\tfor i in 0..{rng.randint(3, 8)} {{")
        w(f"\t\tstep_state(t, i)")
        w(f"\t}}")
        w(f"\tacc = (acc + state_sum(t)) % {MOD}")
    # calls into other modules (and this one), while depth lasts
    calls = []
    if m.deps:
        for d in rng.sample(m.deps, min(len(m.deps), rng.choice([1, 1, 2]))):
            calls.append(f"{d.name}.update{rng.randrange(d.nf)}")
    if j > 0 and rng.random() < 0.3:
        calls.append(f"update{rng.randrange(j)}")
    if calls:
        w(f"\tif depth > 0 {{")
        for c in calls:
            w(f"\t\tacc = (acc + {c}(depth - 1, acc + {j})) % {MOD}")
        w(f"\t}}")
    w(f"\treturn acc")
    w(f"}}")
    return o


def fdg_module(m, plain, rng):
    o = []
    w = o.append
    w(f"// {m.path}.fdg: generated by bench/scale/gen.py")
    for d in m.deps:
        w(f"use {d.path}")
    w("")
    w(f"const SCALE = {m.k % 7 + 2}")
    w("")
    a, b, c = m.structs
    dep = m.deps[0] if m.deps else None
    w(f"struct {a} {{")
    w("\tid: long")
    w("\tcount: int")
    w("\tname: str")
    w("\tweight: f64")
    if not plain:
        w("\ttags: [str]")
    w("}")
    w("")
    w(f"struct {b} {{")
    w("\tvals: [long]")
    w("\tsteps: int")
    if dep:
        w(f"\tlink: {dep.name}.{dep.structs[0]}")
    w("}")
    w("")
    w(f"fn make_item(seed: long) -> {a} {{")
    tags = "" if plain else ", tags: [\"t\"]"
    w(f"\treturn {a} {{ id: seed % 1000, count: int(seed % 50), name: \"{m.name}\", weight: 1.0{tags} }}")
    w("}")
    w("")
    w(f"fn make_list(n: int, seed: long) -> [{a}] {{")
    w(f"\tlet out: [{a}] = []")
    w("\tfor i in 0..n {")
    w("\t\tpush(out, make_item(seed + long(i)))")
    w("\t}")
    w("\treturn out")
    w("}")
    w("")
    w(f"fn new_state(seed: long) -> {b} {{")
    link = f", link: {dep.name}.make_item(seed)" if dep else ""
    w(f"\treturn {b} {{ vals: [seed % 100, 1, 2], steps: 0{link} }}")
    w("}")
    w("")
    w(f"fn step_state(s: {b}, i: int) {{")
    w("\ts.steps += 1")
    w(f"\tpush(s.vals, (s.vals[len(s.vals) - 1] * SCALE + long(i)) % {MOD})")
    w("}")
    w("")
    w(f"fn state_sum(s: {b}) -> long {{")
    w("\tvar t: long = long(s.steps)")
    w("\tfor v in s.vals {")
    w(f"\t\tt = (t + v) % {MOD}")
    w("\t}")
    if dep:
        w(f"\tt = (t + s.link.id) % {MOD}")
    w("\treturn t")
    w("}")
    w("")
    if not plain:
        w("enum Mode { Idle, Run, Stop }")
        w("")
        w("enum Event {")
        w("\tSpawn(int, f64)")
        w(f"\tMove({a})")
        w("\tHit(str)")
        w("\tTick")
        w("}")
        w("")
        w("struct Pool[T] {")
        w("\titems: [T]")
        w("\tcap: int")
        w("}")
        w("")
        w("fn pool_add[T](p: Pool[T], x: T) -> bool {")
        w("\tif len(p.items) >= p.cap {")
        w("\t\treturn false")
        w("\t}")
        w("\tpush(p.items, x)")
        w("\treturn true")
        w("}")
        w("")
        w("fn largest[T: ord](items: [T]) -> T {")
        w("\tvar best = items[0]")
        w("\tfor x in items {")
        w("\t\tif x > best {")
        w("\t\t\tbest = x")
        w("\t\t}")
        w("\t}")
        w("\treturn best")
        w("}")
        w("")
        w(f"fn find_item(items: [{a}], id: long) -> {a}? {{")
        w("\tfor it in items {")
        w("\t\tif it.id == id {")
        w("\t\t\treturn it")
        w("\t\t}")
        w("\t}")
        w("\treturn none")
        w("}")
        w("")
        w("fn parse_n(s: str) -> int! {")
        w("\tif len(s) == 0 {")
        w("\t\tfail(\"empty\")")
        w("\t}")
        w("\treturn len(s)")
        w("}")
        w("")
        w("fn mode_cost(md: Mode) -> long {")
        w("\treturn match md {")
        w("\t\tIdle => 1")
        w("\t\tRun => SCALE")
        w("\t\tStop => 3")
        w("\t}")
        w("}")
        w("")
        w("fn handle(e: Event) -> long {")
        w("\tmatch e {")
        w("\t\tSpawn(n, f) => {")
        w("\t\t\treturn long(n) + long(f * 2.0)")
        w("\t\t}")
        w("\t\tMove(it) => {")
        w("\t\t\treturn it.id + long(it.count)")
        w("\t\t}")
        w("\t\tHit(s) => {")
        w("\t\t\treturn long(len(s))")
        w("\t\t}")
        w("\t\tTick => {")
        w("\t\t\treturn 1")
        w("\t\t}")
        w("\t}")
        w("}")
        w("")
        w(f"fn _scaled(xs: [{a}], f: fn({a}) -> f64) -> f64 {{")
        w("\tvar t = 0.0")
        w("\tfor x in xs {")
        w("\t\tt += f(x)")
        w("\t}")
        w("\treturn t")
        w("}")
        w("")
    for j in range(m.nf):
        o.extend(fdg_update(m, j, m.shapes[j], rng, plain))
        w("")
    # the entry of the module
    w("fn entry(depth: int) -> long {")
    w(f"\tvar acc: long = {m.k}")
    if m.kind == "parallel":
        w("\tlet out = array(64, 0)")
        w("\tparallel for i in 0..64 {")
        w("\t\tout[i] = (i * SCALE) % 17")
        w("\t}")
        w("\tacc += sum(out)")
    elif m.kind == "spawn":
        w("\tlet t1 = spawn update0(depth, 1)")
        w(f"\tlet t2 = spawn update{m.nf - 1}(depth, 2)")
        w(f"\tacc = (acc + wait(t1) + wait(t2)) % {MOD}")
    elif m.kind == "channel":
        w("\tlet c: chan[long] = channel(8)")
        w("\tspawn _produce(c, depth)")
        w("\tfor x in c {")
        w(f"\t\tacc = (acc + x) % {MOD}")
        w("\t}")
    elif m.kind == "mutex":
        w("\tlet m = mutex(new_state(acc))")
        w("\tlet ts = map(range(0, 4), i => spawn _bump(m, i))")
        w("\tfor t in ts {")
        w("\t\twait(t)")
        w("\t}")
        w("\tlock m as s {")
        w(f"\t\tacc = (acc + long(s.steps)) % {MOD}")
        w("\t}")
    if not plain:
        w("\tlet items = make_list(5, acc)")
        w(f"\tacc = (acc + long(_scaled(items, x => x.weight * 2.0))) % {MOD}")
        w("\tsort_by(items, x => -x.id)")
        w(f"\tacc = (acc + items[0].id) % {MOD}")
    for j in range(m.nf):
        w(f"\tacc = (acc + update{j}(depth, acc)) % {MOD}")
    w("\treturn acc")
    w("}")
    if m.kind == "channel":
        w("")
        w("fn _produce(c: chan[long], depth: int) {")
        w("\tfor i in 0..4 {")
        w("\t\tsend(c, update0(depth, long(i)))")
        w("\t}")
        w("\tclose(c)")
        w("}")
    if m.kind == "mutex":
        w("")
        w(f"fn _bump(m: mutex[{b}], i: int) {{")
        w("\tlock m as s {")
        w("\t\tstep_state(s, i)")
        w("\t}")
        w("}")
    if not plain:
        w("")
        w(f"test \"{m.name} entry is stable\" {{")
        w("\tassert entry(0) == entry(0)")
        w("}")
    return o


def fdg_index(pkg, mods):
    o = [f"// {SUBSYS[pkg % len(SUBSYS)]}{pkg // len(SUBSYS)}/index.fdg: generated by bench/scale/gen.py"]
    for m in mods:
        o.append(f"use {m.path}")
    o += ["", "fn run(depth: int) -> long {", "\tvar acc: long = 0"]
    for m in mods:
        o.append(f"\tacc = (acc * 3 + {m.name}.entry(depth)) % {MOD}")
    o += ["\treturn acc", "}"]
    return o


def fdg_main(npkg):
    o = ["// main.fdg: generated by bench/scale/gen.py"]
    for p in range(npkg):
        o.append(f"use {SUBSYS[p % len(SUBSYS)]}{p // len(SUBSYS)}/index as p{p}")
    o += ["", "fn main() {", "\tvar total: long = 0"]
    for p in range(npkg):
        o.append(f"\tlet r{p} = p{p}.run(2)")
        o.append(f"\ttotal = (total + r{p}) % {MOD}")
    o += ["\tprint(total)", "}"]
    return o


# ------------------------------------------------------------------ C, Rust, Go (plain shapes only)

def other_update(lang, m, j, shape, rng):
    """The plain shapes 0, 1 and 7 of fdg_update, drawing from rng in the same order."""
    o = []
    w = o.append
    fn = f"{m.name}_update{j}"
    if lang == "c":
        w(f"long {fn}(int depth, long seed) {{")
        w(f"\tlong acc = seed % {MOD} + {j + 1};")
    elif lang == "rs":
        w(f"pub fn update{j}(depth: i32, seed: i64) -> i64 {{")
        w(f"\tlet mut acc: i64 = seed % {MOD} + {j + 1};")
    else:
        w(f"func Update{j}(depth int32, seed int64) int64 {{")
        w(f"\tacc := seed%{MOD} + {j + 1}")
    if shape == 0:
        n, x, y = rng.randint(4, 12), rng.randint(2, 9), rng.randint(3, 17)
        if lang == "c":
            w(f"\tfor (int i = 0; i < {n}; i++) {{")
            w(f"\t\tif ((acc + i) % 3 == 0) acc = (acc * 31 + i * {x}) % {MOD};")
            w(f"\t\telse acc = (acc + (long)i * {y} + {m.k % 97}) % {MOD};")
            w("\t}")
        elif lang == "rs":
            w(f"\tfor i in 0..{n}i64 {{")
            w(f"\t\tif (acc + i) % 3 == 0 {{ acc = (acc * 31 + i * {x}) % {MOD}; }} else {{ acc = (acc + i * {y} + {m.k % 97}) % {MOD}; }}")
            w("\t}")
        else:
            w(f"\tfor i := int64(0); i < {n}; i++ {{")
            w(f"\t\tif (acc+i)%3 == 0 {{\n\t\t\tacc = (acc*31 + i*{x}) % {MOD}\n\t\t}} else {{\n\t\t\tacc = (acc + i*{y} + {m.k % 97}) % {MOD}\n\t\t}}")
            w("\t}")
    elif shape == 1:
        n, inc = rng.randint(3, 9), rng.randint(1, 5)
        if lang == "c":
            w(f"\tint n = {n};")
            w(f"\t{m.name}_{m.structs[0]} *items = {m.name}_make_list(n, acc);")
            w(f"\tfor (int i = 0; i < n; i++) acc = (acc * 7 + items[i].id + items[i].count) % {MOD};")
            w(f"\tif (n > 2) {{ items[1].count += {inc}; acc = (acc + items[1].count) % {MOD}; }}")
            w("\tfree(items);")
        elif lang == "rs":
            w(f"\tlet mut items = make_list({n}, acc);")
            w(f"\tfor it in &items {{ acc = (acc * 7 + it.id + it.count as i64) % {MOD}; }}")
            w(f"\tif items.len() > 2 {{ items[1].count += {inc}; acc = (acc + items[1].count as i64) % {MOD}; }}")
        else:
            w(f"\titems := MakeList({n}, acc)")
            w(f"\tfor _, it := range items {{\n\t\tacc = (acc*7 + it.Id + int64(it.Count)) % {MOD}\n\t}}")
            w(f"\tif len(items) > 2 {{\n\t\titems[1].Count += {inc}\n\t\tacc = (acc + int64(items[1].Count)) % {MOD}\n\t}}")
    else:
        n = rng.randint(3, 8)
        if lang == "c":
            w(f"\t{m.name}_{m.structs[1]} t = {m.name}_new_state(acc);")
            w(f"\tfor (int i = 0; i < {n}; i++) {m.name}_step_state(&t, i);")
            w(f"\tacc = (acc + {m.name}_state_sum(&t)) % {MOD};")
            w("\tfree(t.vals);")
        elif lang == "rs":
            w("\tlet mut t = new_state(acc);")
            w(f"\tfor i in 0..{n} {{ step_state(&mut t, i); }}")
            w(f"\tacc = (acc + state_sum(&t)) % {MOD};")
        else:
            w("\tt := NewState(acc)")
            w(f"\tfor i := int32(0); i < {n}; i++ {{\n\t\tStepState(t, i)\n\t}}")
            w(f"\tacc = (acc + StateSum(t)) % {MOD}")
    calls = []
    if m.deps:
        for d in rng.sample(m.deps, min(len(m.deps), rng.choice([1, 1, 2]))):
            calls.append((d, rng.randrange(d.nf)))
    if j > 0 and rng.random() < 0.3:
        calls.append((m, rng.randrange(j)))
    if calls:
        w("\tif (depth > 0) {" if lang == "c" else "\tif depth > 0 {")
        for d, f in calls:
            if lang == "c":
                w(f"\t\tacc = (acc + {d.name}_update{f}(depth - 1, acc + {j})) % {MOD};")
            elif lang == "rs":
                q = "" if d is m else f"crate::{d.rs_path()}::"
                w(f"\t\tacc = (acc + {q}update{f}(depth - 1, acc + {j})) % {MOD};")
            else:
                q = "" if d is m else f"{d.name}."
                w(f"\t\tacc = (acc + {q}Update{f}(depth-1, acc+{j})) % {MOD}")
        w("\t}")
    w("\treturn acc;" if lang != "go" else "\treturn acc")
    w("}")
    return o


Mod.rs_path = lambda m: f"{m.path.split('/')[0]}::{m.name}"


def deep_headers(m, step=90):
    """Headers to include before that of m, from the lowest: clang stops at 200 nested #include, and the longest
    chain of a 1M line program is longer. The compiler still reads each header once, only less nested."""
    if "depth" not in m.__dict__ or m.depth > step:
        seen, todo = {m.k: m}, [m]
        while todo:
            for d in todo.pop().deps:
                if d.k not in seen:
                    seen[d.k] = d
                    todo.append(d)
        for d in sorted(seen.values(), key=lambda d: d.k):  # a module depends only on earlier ones
            if "depth" not in d.__dict__:
                d.depth = 1 + max((x.depth for x in d.deps), default=0)
        return sorted((d for d in seen.values() if d is not m and d.depth % step == 0), key=lambda d: d.k)
    return []


def c_files(m, rng):
    a, b, _ = m.structs
    dep = m.deps[0] if m.deps else None
    h = [f"#pragma once", '#include "common.h"']
    for d in m.deps:
        h.append(f'#include "{d.name}.h"')
    h.append(f"typedef struct {{ long id; int count; const char *name; double weight; }} {m.name}_{a};")
    link = f" {dep.name}_{dep.structs[0]} link;" if dep else ""
    h.append(f"typedef struct {{ long *vals; int nvals, cap; int steps;{link} }} {m.name}_{b};")
    h.append(f"{m.name}_{a} {m.name}_make_item(long seed);")
    h.append(f"{m.name}_{a} *{m.name}_make_list(int n, long seed);")
    h.append(f"{m.name}_{b} {m.name}_new_state(long seed);")
    h.append(f"void {m.name}_step_state({m.name}_{b} *s, int i);")
    h.append(f"long {m.name}_state_sum({m.name}_{b} *s);")
    for j in range(m.nf):
        h.append(f"long {m.name}_update{j}(int depth, long seed);")
    h.append(f"long {m.name}_entry(int depth);")
    c = [f'#include "{d.name}.h"' for d in deep_headers(m)] + [f'#include "{m.name}.h"', f"#define SCALE {m.k % 7 + 2}"]
    c.append(f"{m.name}_{a} {m.name}_make_item(long seed) {{ {m.name}_{a} r = {{ seed % 1000, (int)(seed % 50), \"{m.name}\", 1.0 }}; return r; }}")
    c.append(f"{m.name}_{a} *{m.name}_make_list(int n, long seed) {{ {m.name}_{a} *o = malloc(sizeof *o * n); for (int i = 0; i < n; i++) o[i] = {m.name}_make_item(seed + i); return o; }}")
    link = f" s.link = {dep.name}_make_item(seed);" if dep else ""
    c.append(f"{m.name}_{b} {m.name}_new_state(long seed) {{ {m.name}_{b} s; s.cap = 16; s.vals = malloc(sizeof(long) * 16); s.vals[0] = seed % 100; s.vals[1] = 1; s.vals[2] = 2; s.nvals = 3; s.steps = 0;{link} return s; }}")
    c.append(f"void {m.name}_step_state({m.name}_{b} *s, int i) {{ s->steps++; if (s->nvals == s->cap) {{ s->cap *= 2; s->vals = realloc(s->vals, sizeof(long) * s->cap); }} s->vals[s->nvals] = (s->vals[s->nvals - 1] * SCALE + i) % {MOD}; s->nvals++; }}")
    link = f" t = (t + s->link.id) % {MOD};" if dep else ""
    c.append(f"long {m.name}_state_sum({m.name}_{b} *s) {{ long t = s->steps; for (int i = 0; i < s->nvals; i++) t = (t + s->vals[i]) % {MOD};{link} return t; }}")
    for j in range(m.nf):
        c.extend(other_update("c", m, j, m.shapes[j], rng))
    c.append(f"long {m.name}_entry(int depth) {{")
    c.append(f"\tlong acc = {m.k};")
    for j in range(m.nf):
        c.append(f"\tacc = (acc + {m.name}_update{j}(depth, acc)) % {MOD};")
    c.append("\treturn acc;\n}")
    return h, c


def rs_file(m, rng):
    a, b, _ = m.structs
    dep = m.deps[0] if m.deps else None
    o = ["#![allow(unused)]"]
    o.append(f"pub struct {a} {{ pub id: i64, pub count: i32, pub name: &'static str, pub weight: f64 }}")
    link = f" pub link: crate::{dep.rs_path()}::{dep.structs[0]}," if dep else ""
    o.append(f"pub struct {b} {{ pub vals: Vec<i64>, pub steps: i32,{link} }}")
    o.append(f"pub fn make_item(seed: i64) -> {a} {{ {a} {{ id: seed % 1000, count: (seed % 50) as i32, name: \"{m.name}\", weight: 1.0 }} }}")
    o.append(f"pub fn make_list(n: i32, seed: i64) -> Vec<{a}> {{ (0..n).map(|i| make_item(seed + i as i64)).collect() }}")
    link = f", link: crate::{dep.rs_path()}::make_item(seed)" if dep else ""
    o.append(f"pub fn new_state(seed: i64) -> {b} {{ {b} {{ vals: vec![seed % 100, 1, 2], steps: 0{link} }} }}")
    o.append(f"pub fn step_state(s: &mut {b}, i: i32) {{ s.steps += 1; let v = (s.vals[s.vals.len() - 1] * {m.k % 7 + 2} + i as i64) % {MOD}; s.vals.push(v); }}")
    link = f" t = (t + s.link.id) % {MOD};" if dep else ""
    o.append(f"pub fn state_sum(s: &{b}) -> i64 {{ let mut t = s.steps as i64; for v in &s.vals {{ t = (t + v) % {MOD}; }}{link} t }}")
    for j in range(m.nf):
        o.extend(other_update("rs", m, j, m.shapes[j], rng))
    o.append("pub fn entry(depth: i32) -> i64 {")
    o.append(f"\tlet mut acc: i64 = {m.k};")
    for j in range(m.nf):
        o.append(f"\tacc = (acc + update{j}(depth, acc)) % {MOD};")
    o.append("\tacc\n}")
    return o


def go_file(m, rng):
    a, b, _ = m.structs
    dep = m.deps[0] if m.deps else None
    o = [f"package {m.name}", "", "import ("]
    for d in m.deps:
        o.append(f"\t\"scale/{d.path}\"")
    o.append(")")
    o += [f"var _ = {d.name}.MakeItem" for d in m.deps]
    o.append(f"type {a} struct {{\n\tId int64\n\tCount int32\n\tName string\n\tWeight float64\n}}")
    link = f"\tLink {dep.name}.{dep.structs[0]}\n" if dep else ""
    o.append(f"type {b} struct {{\n\tVals []int64\n\tSteps int32\n{link}}}")
    o.append(f"func MakeItem(seed int64) {a} {{\n\treturn {a}{{Id: seed % 1000, Count: int32(seed % 50), Name: \"{m.name}\", Weight: 1.0}}\n}}")
    o.append(f"func MakeList(n int32, seed int64) []{a} {{\n\tout := make([]{a}, 0, n)\n\tfor i := int32(0); i < n; i++ {{\n\t\tout = append(out, MakeItem(seed+int64(i)))\n\t}}\n\treturn out\n}}")
    link = f", Link: {dep.name}.MakeItem(seed)" if dep else ""
    o.append(f"func NewState(seed int64) *{b} {{\n\treturn &{b}{{Vals: []int64{{seed % 100, 1, 2}}, Steps: 0{link}}}\n}}")
    o.append(f"func StepState(s *{b}, i int32) {{\n\ts.Steps++\n\ts.Vals = append(s.Vals, (s.Vals[len(s.Vals)-1]*{m.k % 7 + 2}+int64(i))%{MOD})\n}}")
    link = f"\tt = (t + s.Link.Id) % {MOD}\n" if dep else ""
    o.append(f"func StateSum(s *{b}) int64 {{\n\tt := int64(s.Steps)\n\tfor _, v := range s.Vals {{\n\t\tt = (t + v) % {MOD}\n\t}}\n{link}\treturn t\n}}")
    for j in range(m.nf):
        o.extend(other_update("go", m, j, m.shapes[j], rng))
    o.append("func Entry(depth int32) int64 {")
    o.append(f"\tacc := int64({m.k})")
    for j in range(m.nf):
        o.append(f"\tacc = (acc + Update{j}(depth, acc)) % {MOD}")
    o.append("\treturn acc\n}")
    return o


# ------------------------------------------------------------------ driver

def parse_size(s):
    s = s.lower()
    mul = 1
    if s.endswith("k"):
        s, mul = s[:-1], 1000
    elif s.endswith("m"):
        s, mul = s[:-1], 1000000
    return int(float(s) * mul)


def generate(lines, out, lang="fdg", plain=False, seed=1):
    plain = plain or lang != "fdg"
    mods, npkg = plan(lines, plain, seed)
    if os.path.exists(out):
        shutil.rmtree(out)
    os.makedirs(out)
    total = 0

    def put(rel, text_lines):
        nonlocal total
        p = os.path.join(out, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w") as f:
            f.write("\n".join(text_lines) + "\n")
        total += len(text_lines)
    pkgs = {}
    for m in mods:
        pkgs.setdefault(m.pkg, []).append(m)
    for m in mods:
        rng = random.Random(seed * 1000003 + m.k)  # each module on its own: one changed module changes only itself
        if lang == "fdg":
            put(m.path + ".fdg", fdg_module(m, plain, rng))
        elif lang == "c":
            h, c = c_files(m, rng)
            put(f"{m.name}.h", h)
            put(f"{m.name}.c", c)
        elif lang == "rs":
            put(f"src/{m.path}.rs", rs_file(m, rng))
        else:
            put(f"{m.path}/{m.name}_.go", go_file(m, rng))  # path_386.go would be for the 386 only
    if lang == "fdg":
        for p, ms in pkgs.items():
            put(f"{SUBSYS[p % len(SUBSYS)]}{p // len(SUBSYS)}/index.fdg", fdg_index(p, ms))
        put("main.fdg", fdg_main(npkg))
    elif lang == "c":
        put("common.h", ["#pragma once", "#include <stdio.h>", "#include <stdlib.h>"])
        o = ['#include "common.h"'] + [f'#include "{m.name}.h"' for m in mods] + ["int main(void) {", "\tlong total = 0;"]
        for p, ms in pkgs.items():
            o.append("\t{ long acc = 0;")
            o += [f"\tacc = (acc * 3 + {m.name}_entry(2)) % {MOD};" for m in ms]
            o.append(f"\ttotal = (total + acc) % {MOD}; }}")
        o += ['\tprintf("%ld\\n", total);', "\treturn 0;", "}"]
        put("main.c", o)
    elif lang == "rs":
        dirs = {}
        for m in mods:
            dirs.setdefault(m.path.split("/")[0], []).append(m.name)
        for d, names in dirs.items():
            put(f"src/{d}/mod.rs", [f"pub mod {n};" for n in names])
        o = [f"mod {d};" for d in dirs] + ["fn main() {", "\tlet mut total: i64 = 0;"]
        for p, ms in pkgs.items():
            o.append("\t{ let mut acc: i64 = 0;")
            o += [f"\tacc = (acc * 3 + {m.rs_path()}::entry(2)) % {MOD};" for m in ms]
            o.append(f"\ttotal = (total + acc) % {MOD}; }}")
        o += ['\tprintln!("{}", total);', "}"]
        put("src/main.rs", o)
        put("Cargo.toml", ["[package]", 'name = "scale"', 'version = "0.1.0"', 'edition = "2021"', "", "[profile.release]", "incremental = true"])
    else:
        put("go.mod", ["module scale", "", "go 1.21"])
        o = ["package main", "", "import (", '\t"fmt"'] + [f'\t"scale/{m.path}"' for m in mods] + [")", "func main() {", "\ttotal := int64(0)"]
        for p, ms in pkgs.items():
            o.append("\t{\n\tacc := int64(0)")
            o += [f"\tacc = (acc*3 + {m.name}.Entry(2)) % {MOD}" for m in ms]
            o.append(f"\ttotal = (total + acc) % {MOD}\n\t}}")
        o += ["\tfmt.Println(total)", "}"]
        put("main.go", o)
    return total, len(mods), npkg


if __name__ == "__main__":
    args = sys.argv[1:]
    lang, plain, seed = "fdg", False, 1
    if "--plain" in args:
        args.remove("--plain")
        plain = True
    for flag in ("--lang", "--seed"):
        if flag in args:
            i = args.index(flag)
            v = args[i + 1]
            del args[i:i + 2]
            if flag == "--lang":
                lang = v
            else:
                seed = int(v)
    if not args:
        sys.exit(__doc__)
    lines = parse_size(args[0])
    tag = lang + ("-plain" if plain and lang == "fdg" else "")
    out = args[1] if len(args) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "out", f"{tag}-{args[0]}")
    total, n, npkg = generate(lines, out, lang, plain, seed)
    print(f"{out}: {total} lines, {n} modules, {npkg} packages")
