#!/usr/bin/env python3
"""Random programs that move nodes between linked structures, in loops that run for a while.

Each program has a node type with some of the fields next, left, kids, by, box and name, a world with roots of several kinds,
and functions that replace, move, share, cut and rebuild parts of it. After each round it prints a digest of all
that can be reached, so a value that was freed too early shows. The interpreter, which frees only at the end of a
function, says what is right. Compared with it: `run`, `build --release`, and with --asan the C under ASan.

usage: tools/movefuzz.py --fledge PATH [--seconds N] [--jobs N] [--seed N] [--out DIR] [--asan] [--count N] [--rounds N]
"""
import argparse, os, random, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

FIELDS = ["next", "left", "kids", "by", "box", "name", "data"]
TYPES = {"next": "Node?", "left": "Node?", "kids": "[Node]", "by": "{int: Node}", "box": "Box?", "name": "str", "data": "[int]"}
EMPTY = {"next": "none", "left": "none", "kids": "[]", "by": "{}", "box": "none"}


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        r = self.r
        n = r.randint(1, 3)
        self.fields = sorted(r.sample(["next", "left", "kids", "by", "box"], n), key=FIELDS.index)
        if "next" not in self.fields and "left" not in self.fields and r.random() < 0.7:
            self.fields.insert(0, "next")
        self.values = [f for f in ("name", "data") if r.random() < 0.4]
        # few programs share on purpose: mostly each node has one owner, which is what the compiler should prove
        self.share = r.choice([0, 0, 0, 0.05, 0.3])
        self.links = [f for f in self.fields if TYPES[f] == "Node?"]
        self.roots = ["a", "b"] + (["c"] if r.random() < 0.3 else [])
        self.uses_box = "box" in self.fields
        self.lists = r.random() < 0.5 or "kids" in self.fields
        self.maps = r.random() < 0.4 or "by" in self.fields
        self.text = r.random() < 0.4
        kinds = ["push_front", "pop_front", "move", "cut", "clear", "walk", "walk_cut", "reverse", "list", "map", "box", "value", "replace", "call"]
        self.only = r.choice([None, set(r.sample(kinds, r.randint(1, 4)) + ["call"] + (["title"] if self.text else []))])
        self.size = r.choice([1, 2, 3, 6])
        self.simple = r.random() < 0.3  # nodes are only made, replaced and dropped, never moved
        if self.simple:
            self.text = self.text or r.random() < 0.5
            self.only = {"replace", "clear", "value", "call"} | ({"title"} if self.text else set())
        self.n = 0
        self.funs = []
        self.sigs = []  # (name, kind): kind w: fn(w, i), take: fn(w) -> Node?, put: fn(w, x: Node?), node: fn(n, i), make: fn(i) -> Node

    def var(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def new(self, i, over=None):
        """A new node; over: {field: expression}"""
        over = over or {}
        fs = [f"id: {i}"]
        for f in self.fields:
            fs.append(f"{f}: {over.get(f, EMPTY[f])}")
        if "name" in self.values:
            fs.append(f'name: $"node number {{{i}}}"')
        if "data" in self.values:
            fs.append(f"data: [{i}, {i} + 1, {i} + 2]")
        return "Node { " + ", ".join(fs) + " }"

    # places of type Node?: roots of the world, or links of the nodes in scope
    def place(self, sc, deep=True):
        c = [f"w.{x}" for x in self.roots] if sc["w"] else []
        if deep:
            c += [f"{n}.{l}" for n in sc["n"] for l in self.links]
        return self.r.choice(c) if c else None

    def node(self, sc):
        return self.r.choice(sc["n"]) if sc["n"] else None

    def lists_in(self, sc):
        c = []
        if sc["w"] and self.lists:
            c += ["w.xs", "w.ys"]
        if "kids" in self.fields:
            c += [f"{n}.kids" for n in sc["n"]]
        return c

    def maps_in(self, sc):
        c = []
        if sc["w"] and self.maps:
            c += ["w.m"]
        if "by" in self.fields:
            c += [f"{n}.by" for n in sc["n"]]
        return c

    def block(self, sc, depth, size):
        out = []
        sc = {"w": sc["w"], "n": list(sc["n"]), "i": sc["i"], "loop": sc.get("loop", False)}
        for _ in range(self.r.randint(1, size)):
            out += self.stmt(sc, depth)
        return out

    def ind(self, lines):
        return ["\t" + l for l in lines]

    def stmt(self, sc, depth):
        r, i = self.r, sc["i"]
        kinds = ["push_front"] * 4 + ["pop_front"] * 4 + ["move"] * 5 + ["cut"] * 3 + ["clear", "walk", "walk_cut", "swap", "reverse"] + ["call"] * 4
        kinds += ["list"] * (4 if self.lists_in(sc) else 0) + ["map"] * (4 if self.maps_in(sc) else 0)
        kinds += ["box"] * (3 if self.uses_box else 0) + ["value"] * (3 if self.values else 0) + ["title"] * (3 if self.text else 0) + ["share"] * 3
        kinds += ["if"] * 2 + ["replace"] * 2 + ["loop"]
        # half of the programs do few different things: one store that nothing is known about turns freeing off
        if self.only:
            kinds = [x for x in kinds if x in self.only] or kinds
        k = r.choice(kinds)
        p = self.place(sc)
        ln = r.choice(self.links) if self.links else None
        if k == "push_front" and p and ln:
            if r.random() < 0.5:
                return [f"{p} = {self.new(i, {ln: p})}"]
            v = self.var("n")
            s = [f"let {v} = {self.new(i)}", f"{v}.{ln} = {p}", f"{p} = {v}"]
            if r.random() < 0.3:
                s.append(f"w.sum += {v}.id" if sc["w"] else f"{v}.id += 1")
            return s
        if k == "pop_front" and p and ln:
            v = self.var("n")
            s = [f"if let {v} = {p} {{", f"\t{p} = {v}.{ln}"]
            if sc["w"] and r.random() < 0.6:
                s.append(f"\tw.sum = w.sum*3%1009+{v}.id")
            return s + ["}"]
        if k == "move" and p and ln:
            q = self.place(sc, deep=r.random() < 0.5)
            if not q:
                return []
            v = self.var("n")
            form = r.randint(0, 3)
            if form == 0:
                return [f"if let {v} = {p} {{", f"\t{p} = {v}.{ln}", f"\t{v}.{ln} = {q}", f"\t{q} = {v}", "}"]
            if form == 1:
                t = self.var("t")
                return [f"let {t} = {p}", f"if let {v} = {t} {{", f"\t{p} = {v}.{ln}", f"\t{v}.{ln} = {q}", f"\t{q} = {t}", "}"]
            if form == 2:
                return [f"{q} = {p}", f"{p} = none"] if p != q else []
            t = self.var("t")
            return [f"let {t} = {p}", f"{p} = {q}", f"{q} = {t}"]
        if k == "cut" and p and ln:
            v, u = self.var("n"), self.var("n")
            return [f"if let {v} = {p} {{", f"\tif let {u} = {v}.{ln} {{", f"\t\t{v}.{ln} = {u}.{r.choice(self.links)}", "\t}", "}"]
        if k == "clear" and p:
            return [f"{p} = none"]
        if k == "replace" and p:
            return [f"{p} = {self.new(i)}"]
        if k == "swap" and sc["w"]:
            t = self.var("t")
            return [f"let {t} = w.a", "w.a = w.b", f"w.b = {t}"]
        if k == "reverse" and p and ln and sc["w"]:
            a, b, v = self.var("r"), self.var("k"), self.var("n")
            return [f"var {a}: Node? = none", f"for {b} in 0..6 {{", f"\tif let {v} = {p} {{", f"\t\t{p} = {v}.{ln}", f"\t\t{v}.{ln} = {a}",
                    f"\t\t{a} = {v}", "\t}", "}", f"{p} = {a}"]
        if k in ("walk", "walk_cut") and p and ln:
            at, b, v = self.var("at"), self.var("k"), self.var("n")
            inner = {"w": sc["w"], "n": sc["n"] + [v], "i": i}
            body = self.block(inner, depth + 1, 2) if depth < 2 and r.random() < 0.4 else []
            if k == "walk_cut":
                u = self.var("n")
                body += [f"if let {u} = {v}.{ln} {{", f"\tif {u}.id%3=={r.randint(0, 2)} {{", f"\t\t{v}.{ln} = {u}.{ln}", "\t}", "}"]
            if sc["w"]:
                body.append(f"w.sum = (w.sum*5+{v}.id)%10007")
            return [f"var {at} = {p}", f"for {b} in 0..{r.randint(2, 7)} {{", f"\tif let {v} = {at} {{"] + self.ind(self.ind(body)) + [f"\t\t{at} = {v}.{ln}", "\t}", "}"]
        if k == "list":
            xs = r.choice(self.lists_in(sc))
            f = r.randint(0, 8)
            v = self.var("n")
            if f <= 1:
                return [f"if len({xs})<8 {{", f"\tpush({xs}, {self.new(i)})", "}"]
            if f == 2:
                return [f"if len({xs})>0 {{", f"\tlet {v} = pop({xs})", f"\t{v}.id += 1"] + self.ind(self.give(sc, v)) + ["}"]
            if f == 3:
                return [f"if len({xs})>1 {{", f"\tremove({xs}, {r.randint(0, 1)})", "}"]
            if f == 4:
                return [f"if len({xs})>1 {{", f"\t{xs}[{r.randint(0, 1)}] = {self.new(i)}", "}"]
            if f == 5:
                ys = r.choice(self.lists_in(sc))
                return [f"if len({xs})>0 && len({ys})<8 {{", f"\tpush({ys}, pop({xs}))", "}"]
            if f == 6 and p:
                return [f"if let {v} = {p} {{", f"\tif len({xs})<8 {{", f"\t\tpush({xs}, {v})", f"\t\t{p} = {v + '.' + ln if ln else 'none'}"] + ([f"\t\t{v}.{ln} = none"] if ln else []) + ["\t}", "}"]
            if f == 7:
                return [f"{xs} = []"]
            t = self.var("t")
            return [f"if len({xs})>1 {{", f"\tlet {t} = {xs}[0]", f"\t{xs}[0] = {xs}[1]", f"\t{xs}[1] = {t}", "}"]
        if k == "map":
            m = r.choice(self.maps_in(sc))
            f = r.randint(0, 5)
            key = r.choice([f"{i}%5", str(r.randint(0, 4))])
            v = self.var("n")
            if f <= 1:
                return [f"{m}[{key}] = {self.new(i)}"]
            if f == 2:
                return [f"if has({m}, {key}) {{", f"\tremove({m}, {key})", "}"]
            if f == 3:
                return [f"if has({m}, {key}) {{", f"\tlet {v} = {m}[{key}]", f"\tremove({m}, {key})"] + self.ind(self.give(sc, v)) + ["}"]
            if f == 4 and p:
                return [f"if let {v} = {p} {{", f"\t{p} = {v + '.' + ln if ln else 'none'}"] + ([f"\t{v}.{ln} = none"] if ln else []) + [f"\t{m}[{key}] = {v}", "}"]
            return [f"{m} = {{}}"]
        if k == "box":
            hs = ([f"w.box"] if sc["w"] else []) + [f"{n}.box" for n in sc["n"]]
            if not hs:
                return []
            h, v = r.choice(hs), self.var("n")
            f = r.randint(0, 4)
            if f <= 1:
                return [f"{h} = {r.choice([f'Full({self.new(i)})', 'Empty', f'Text($' + chr(34) + 'box number {' + i + '}' + chr(34) + ')'])}"]
            if f == 2 and p:
                return [f"if let {v} = {p} {{", f"\t{p} = {v + '.' + ln if ln else 'none'}"] + ([f"\t{v}.{ln} = none"] if ln else []) + [f"\t{h} = Full({v})", "}"]
            if f == 3:
                g = r.choice(hs)
                return [f"{h} = {g}"] + ([f"{g} = none"] if g != h else [])
            b = self.var("b")
            return [f"if let {b} = {h} {{", f"\tmatch {b} {{", f"\t\tFull({v}) => {{", f"\t\t\t{h} = none"] + self.ind(self.ind(self.ind(self.give(sc, v)))) + ["\t\t}", "\t\tText(s) => {", f"\t\t\t{h} = none", "\t\t}", "\t\tEmpty => {}", "\t}", "}"]
        if k == "title" and sc["w"]:
            n = self.node(sc) if "name" in self.values else None
            f = r.randint(0, 5)
            if f <= 1:
                return [f'w.title = $"title number {{{i}}}"']
            if f == 2:
                return [f"{n}.name = w.title" if n else "w.last[0] = w.title"]
            if f == 3:
                return [f"w.title = {n}.name" if n else f"w.last[{i}%4] = w.title"]
            if f == 4:
                return [f"w.last[{i}%4] = w.title"]
            return ["if len(w.names)<200 {", "\tpush(w.names, w.title)", "}"]
        if k == "value":
            n = self.node(sc)
            if not n:
                return []
            if "name" in self.values:
                if sc["w"] and r.random() < 0.5:
                    return [f"if len(w.names)<200 {{", f"\tpush(w.names, {n}.name)", "}"]
                return [f'{n}.name = $"renamed to {{{i}}}"']
            return [f"{n}.data = [{i}, {i}*2]"]
        if k == "share" and r.random() < self.share:
            q = self.place(sc)
            n = self.node(sc)
            c = []
            if p and q and p != q:
                c.append([f"{q} = {p}"])
            if n and q:
                c.append([f"{q} = {n}"])
            if n and self.lists_in(sc):
                xs = r.choice(self.lists_in(sc))
                c.append([f"if len({xs})<8 {{", f"\tpush({xs}, {n})", "}"])
            if n and self.maps_in(sc):
                c.append([f"{r.choice(self.maps_in(sc))}[{r.randint(0, 4)}] = {n}"])
            return r.choice(c) if c else []
        if k == "if" and depth < 2:
            s = [f"if {i}%{r.randint(2, 5)}=={r.randint(0, 1)} {{"] + self.ind(self.block(sc, depth + 1, 2))
            if r.random() < 0.4:
                s += ["} else {"] + self.ind(self.block(sc, depth + 1, 2))
            return s + ["}"]
        if k == "loop" and depth < 1:
            j = self.var("j")
            inner = dict(sc, i=f"({i}+{j})")
            return [f"for {j} in 0..{r.randint(2, 4)} {{"] + self.ind(self.block(inner, depth + 1, 3)) + ["}"]
        if k == "call" and self.sigs:
            name, kind = r.choice(self.sigs)
            if kind == "w" and sc["w"]:
                return [f"{name}(w, {i})"]
            if kind == "take" and sc["w"] and p:
                puts = [n for n, kk in self.sigs if kk == "put"]
                if puts and r.random() < 0.6:
                    return [f"{r.choice(puts)}(w, {name}(w))"]
                if r.random() < 0.5:
                    return [f"{p} = {name}(w)"]
                v = self.var("n")
                return [f"if let {v} = {name}(w) {{"] + self.ind(self.give(sc, v)) + ["}"]
            if kind == "put" and sc["w"]:
                return [f"{name}(w, {self.new(i)})"]
            if kind == "node" and self.node(sc):
                return [f"{name}({self.node(sc)}, {i})"]
            if kind == "make":
                if p and r.random() < 0.5:
                    return [f"{p} = {name}({i})"]
                v = self.var("n")
                return [f"let {v} = {name}({i})"] + self.give(sc, v)
        return []

    def give(self, sc, v):
        """Statements that give the node v, which nobody holds, to one owner, or drop it"""
        r = self.r
        p = self.place(sc)
        ln = r.choice(self.links) if self.links else None
        c = [[]]
        if p:
            c.append(([f"{v}.{ln} = {p}"] if ln else []) + [f"{p} = {v}"])
        if self.lists_in(sc):
            xs = r.choice(self.lists_in(sc))
            c.append([f"if len({xs})<8 {{", f"\tpush({xs}, {v})", "}"])
        if self.maps_in(sc):
            c.append([f"{r.choice(self.maps_in(sc))}[{r.randint(0, 4)}] = {v}"])
        return r.choice(c)

    def fun(self, kind):
        r = self.r
        name = f"{kind}{len(self.funs)}"
        ln = r.choice(self.links) if self.links else None
        root = r.choice(self.roots)
        v = self.var("n")
        if kind == "w":
            head, body = f"fn {name}(w: World, i: int) {{", self.block({"w": True, "n": [], "i": "i"}, 0, self.size)
        elif kind == "node":
            head, body = f"fn {name}(n: Node, i: int) {{", self.block({"w": False, "n": ["n"], "i": "i"}, 0, min(self.size, 3))
        elif kind == "take":
            head = f"fn {name}(w: World) -> Node? {{"
            if ln and r.random() < 0.5:
                body = [f"let t = w.{root}", f"if let {v} = t {{", f"\tw.{root} = {v}.{ln}"] + ([f"\t{v}.{ln} = none"] if r.random() < 0.8 else []) + ["}", "return t"]
            elif ln:
                body = [f"if let {v} = w.{root} {{", f"\tw.{root} = {v}.{ln}", f"\t{v}.{ln} = none", f"\treturn {v}", "}", "return none"]
            else:
                body = [f"let t = w.{root}", f"w.{root} = none", "return t"]
        elif kind == "put":
            head = f"fn {name}(w: World, x: Node?) {{"
            body = [f"if let {v} = x {{"] + ([f"\t{v}.{ln} = w.{root}"] if ln else []) + [f"\tw.{root} = {r.choice([v, 'x'])}", "}"]
        else:
            head = f"fn {name}(i: int) -> Node {{"
            over = {ln: self.new("(i+1)")} if ln and r.random() < 0.5 else {}
            body = [f"let {v} = {self.new('i', over)}"] + self.block({"w": False, "n": [v], "i": "i"}, 1, 2) + [f"return {v}"]
        self.funs.append([head] + self.ind(body or ["w.sum += 1" if kind == "w" else "n.id += 0"]) + ["}"])
        self.sigs.append((name, kind))

    def program(self, rounds):
        r = self.r
        for _ in range(r.randint(2, 6)):
            self.fun(r.choice(["w", "node"] if self.simple else ["w", "w", "w", "node", "take", "put", "make"]))
        w = {"w": True, "n": [], "i": "i"}
        body = self.block(w, 0, self.size)
        for name, kind in self.sigs:
            if kind == "w" and r.random() < 0.7:
                body.append(f"{name}(w, i)")
        o = ["struct Node {", "\tid: int"] + [f"\t{f}: {TYPES[f]}" for f in self.fields + self.values] + ["}", ""]
        if self.uses_box:
            o += ["enum Box {", "\tFull(Node)", "\tText(str)", "\tEmpty", "}", ""]
        wf = [(x, "Node?", "none") for x in self.roots]
        if self.lists:
            wf += [("xs", "[Node]", "[]"), ("ys", "[Node]", "[]")]
        if self.maps:
            wf += [("m", "{int: Node}", "{}")]
        if self.uses_box:
            wf += [("box", "Box?", "none")]
        wf += [("names", "[str]", "[]"), ("last", "{int: str}", "{}")]
        wf += [("title", "str", '"title"'), ("sum", "int", "0"), ("left", "int", "0")]
        o += ["struct World {"] + [f"\t{a}: {t}" for a, t, _ in wf] + ["}", ""]
        # the digest visits at most w.left nodes: programs may make cycles
        o += ["fn mix(w: World, x: int) {", "\tw.sum = (w.sum%100003*31+x%1009+1009)%1000003", "}", "",
              "fn see_text(w: World, s: str) {", "\tmix(w, len(s))", "\tfor i in 0..len(s) {", "\t\tmix(w, s[i])", "\t}", "}", ""]
        s = ["fn see(w: World, n: Node, depth: int) {", "\tif w.left<=0 || depth>40 {", "\t\tmix(w, 7)", "\t\treturn", "\t}", "\tw.left -= 1", "\tmix(w, n.id)"]
        if "name" in self.values:
            s += ["\tsee_text(w, n.name)"]
        if "data" in self.values:
            s += ["\tfor d in n.data {", "\t\tmix(w, d)", "\t}"]
        for f in self.links:
            s += [f"\tsee_link(w, n.{f}, depth+1)"]
        if "kids" in self.fields:
            s += ["\tfor k in n.kids {", "\t\tsee(w, k, depth+1)", "\t}"]
        if "by" in self.fields:
            s += ["\tfor k in keys(n.by) {", "\t\tmix(w, k)", "\t\tsee(w, n.by[k], depth+1)", "\t}"]
        if self.uses_box:
            s += ["\tsee_box(w, n.box, depth+1)"]
        o += s + ["}", "", "fn see_link(w: World, l: Node?, depth: int) {", "\tif let n = l {", "\t\tsee(w, n, depth)", "\t} else {", "\t\tmix(w, 3)", "\t}", "}", ""]
        if self.uses_box:
            o += ["fn see_box(w: World, b: Box?, depth: int) {", "\tif let x = b {", "\t\tmatch x {", "\t\t\tFull(n) => see(w, n, depth)", "\t\t\tText(s) => see_text(w, s)", "\t\t\tEmpty => mix(w, 5)", "\t\t}", "\t}", "}", ""]
        d = ["fn digest(w: World) -> int {", "\tw.left = 300"] + [f"\tsee_link(w, w.{x}, 0)" for x in self.roots]
        if self.lists:
            d += ["\tfor n in w.xs {", "\t\tsee(w, n, 0)", "\t}", "\tfor n in w.ys {", "\t\tsee(w, n, 0)", "\t}"]
        if self.maps:
            d += ["\tfor k in keys(w.m) {", "\t\tmix(w, k)", "\t\tsee(w, w.m[k], 0)", "\t}"]
        if self.uses_box:
            d += ["\tsee_box(w, w.box, 0)"]
        if True:
            d += ["\tsee_text(w, w.title)", "\tfor k in keys(w.last) {", "\t\tsee_text(w, w.last[k])", "\t}"]
            d += ["\tfor s in w.names {", "\t\tsee_text(w, s)", "\t}"]
        o += d + ["\treturn w.sum", "}", ""]
        for f in self.funs:
            o += f + [""]
        init = "World { " + ", ".join(f"{a}: {z}" for a, _, z in wf) + " }"
        run = [f"let w = {init}", f"for i in 0..{rounds} {{"] + self.ind(body) + ["\tprint(digest(w))", "}"]
        if r.random() < 0.3:
            o += ["fn work(k: int) {"] + self.ind(run) + ["}", "", "fn main() {", "\twork(1)", "\twork(2)", "}"]
        else:
            o += ["fn main() {"] + self.ind(run) + ["}"]
        return "\n".join(o) + "\n"


SLIPS = """struct Slip {
	id: int
	text: str
	next: Slip?
}

struct Slips {
	top: Slip?
	sum: int
}

fn slip_in(l: Slips, i: int) {
	l.top = Slip { id: i, text: $"slip {i}", next: l.top }
}

fn slip_out(l: Slips) {
	if let s = l.top {
		l.top = s.next
		assert s.text==$"slip {s.id}"
		l.sum = (l.sum*7+s.id)%1000003
		delete s
	}
}

fn slip_cut(l: Slips) {
	if let s = l.top {
		if let t = s.next {
			s.next = t.next
			l.sum = (l.sum*5+t.id)%1000003
			delete t
		}
	}
}

"""


def slips(text, r):
    """The same program with a list of its own whose items it deletes by hand, between its other steps."""
    lines, done = text.split("\n"), []
    for l in lines:
        t = l.strip()
        ind = l[:len(l) - len(l.lstrip("\t"))]
        if t == "print(digest(w))":
            for _ in range(r.randrange(1, 4)):
                done.append(ind + r.choice(["slip_in(slips, i)", "slip_in(slips, i+1)", "slip_out(slips)", "slip_cut(slips)"]))
            done += [l, ind + "print(slips.sum)"]
            continue
        done.append(l)
        if t.startswith("let w = World {"):
            done.append(ind + "let slips = Slips { top: none, sum: 0 }")
        elif t.startswith("for i in 0..") and len(ind) == 1 and any(x.strip().startswith("let slips = ") for x in done):
            done += [ind + "\tslip_in(slips, i)"] + ([ind + "\tslip_out(slips)"] if r.random() < 0.5 else [])
    return SLIPS + "\n".join(done)


def spots(text, r):
    """The same program that also deletes the arrays and maps around the nodes by hand, empty ones and full ones.
    No statement of Gen.stmt keeps a second reference to a whole array or map, so none is used after its delete."""
    lists = [x for x in ("xs", "ys") if f"\t{x}: [Node]" in text]
    maps = ["m"] if "\tm: {int: Node}" in text else []

    def step(k):
        c = [[f"let {k} = [i, i+1]", f"push({k}, i+2)", f"mix(w, {k}[2])", f"delete {k}"],
             [f"let {k} = {{i: \"a\", i+1: \"b\"}}", f"see_text(w, {k}[i+1])", f"delete {k}"]]
        for x in lists:
            y = r.choice(lists)
            c += [[f"let {k} = w.{x}", f"w.{x} = []", f"delete {k}"]]
            c += [[f"let {k} = w.{x}", f"w.{x} = []", f"while len({k})>0 {{", f"\tpush(w.{y}, pop({k}))", "}", f"delete {k}"]] * 2
        for m in maps:
            c += [[f"let {k} = w.{m}", f"w.{m} = {{}}", f"delete {k}"]] * 2
        return r.choice(c)

    done, n = [], 0
    for l in text.split("\n"):
        if l.strip() == "print(digest(w))":
            ind = l[:len(l) - len(l.lstrip("\t"))]
            for _ in range(r.randrange(1, 4)):
                n += 1
                done += [ind + x for x in step(f"gone{n}")]
        done.append(l)
    return "\n".join(done)


def out(cmd, limit=60, env=None):
    try:
        p = subprocess.run(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=limit)
        return p.stdout.decode("utf8", "replace"), p.returncode
    except subprocess.TimeoutExpired:
        return "timeout", -1


def one(a, seed):
    """(seed, None | what is wrong, bad program?)"""
    src = Gen(seed).program(a.rounds)
    if a.slips:
        src = slips(src, random.Random(seed))
    if a.spots:
        src = spots(src, random.Random(seed + 1))
    b = f"{a.out}/m{seed}"
    with open(b + ".fdg", "w") as f:
        f.write(src)
    plain = {k: v for k, v in os.environ.items() if k != "FLEDGE_LINEAR"}  # what is right comes without drops
    want, code = out([a.fledge, "run", "--interpret", b + ".fdg"], env=plain)
    if '"ok":false' in want and "FDG1" not in want:
        return seed, "does not compile: " + want[:300], True
    if want == "timeout":
        os.remove(b + ".fdg")
        return seed, None, True
    bad = []
    if out([a.fledge, "run", b + ".fdg"])[0] != want:
        bad.append("run")
    if a.release or a.asan:
        t, c = out([a.fledge, "build", "--release", b + ".fdg", "-o", b + ".bin", "--emit-c", b + ".c"], 120)
        if c != 0:
            bad.append("build " + t[:200])
        elif out([b + ".bin"])[0] != want:
            bad.append("release")
        if a.asan and c == 0:
            t, c = out(["clang", "-O1", "-g", "-fsanitize=address,undefined", "-fwrapv", "-w", b + ".c", "-o", b + ".asan", "-lm"], 120)
            if c != 0 or out([b + ".asan"], 120)[0] != want:
                bad.append("asan")
        for x in (".bin", ".asan", ".c"):
            if os.path.exists(b + x):
                os.remove(b + x)
        subprocess.run(["rm", "-rf", b + ".asan.dSYM"])
    if not bad:
        os.remove(b + ".fdg")
    return seed, ", ".join(bad) or None, False


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--fledge", default="target/release/fledge")
    p.add_argument("--seconds", type=float, default=20)
    p.add_argument("--count", type=int, default=0, help="this many programs instead of --seconds")
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--rounds", type=int, default=60)
    p.add_argument("--out", default="/tmp/movefuzz")
    p.add_argument("--release", action="store_true")
    p.add_argument("--asan", action="store_true", help="also release")
    p.add_argument("--spots", action="store_true", help="also delete arrays and maps of nodes by hand")
    p.add_argument("--slips", action="store_true", help="also a list whose items the program deletes by hand")
    a = p.parse_args()
    a.fledge = os.path.abspath(a.fledge)
    os.makedirs(a.out, exist_ok=True)
    end, seed, done, skipped, wrong = time.time() + a.seconds, a.seed * 1000003, 0, 0, 0
    with ThreadPoolExecutor(a.jobs) as ex:
        while (done < a.count) if a.count else (time.time() < end):
            n = min(a.jobs * 4, a.count - done) if a.count else a.jobs * 4
            for s, w, skip in ex.map(lambda s: one(a, s), range(seed, seed + n)):
                done += 1
                skipped += skip
                if w:
                    wrong += 1
                    print(f"{a.out}/m{s}.fdg: {w}", flush=True)
            seed += n
    print(f"movefuzz: {done} programs, {skipped} skipped, {wrong} wrong")
    sys.exit(1 if wrong else 0)


main()
