# MultiPL-E translator for Fledge: turns a HumanEval problem (Python prompt and asserts) into a Fledge prompt and a
# test program, through MultiPL-E's dataset_builder/generic_translator.py (the interface of its humaneval_to_*.py).
#
# Types: int -> long (Fledge's int is 32-bit and stops on overflow; Rust's translator uses isize the same way),
# float -> f64, str, bool, List[T] -> [T], Dict[K, V] -> {K: V}, Optional[T] -> T?. Tuples become arrays when all
# their items have one type, as in MultiPL-E's Lua and TypeScript; other tuples, Union and Any are not
# translated (the problem is skipped, as the Rust translator does).
#
# Tests: Fledge's == does not compare arrays or maps, so each assert compares a text form of both sides, made by
# functions generated for the return type. Arguments and the expected value are first put in typed `let`s, which
# gives empty lists and maps their type.
import ast
import re
from typing import List

from base_language_translator import quote_string

DOC_LINE = re.compile("\n(\\s*)")
# words of Fledge that Python allows as names; such a parameter gets a "_" at the end
KEYWORDS = {"test", "fn", "let", "var", "match", "struct", "enum", "use", "const", "spawn", "parallel", "lock", "extern",
            "link", "fail", "none", "true", "false"}
INT = re.compile(r"(?<![\w.])(-?\d+)(?![\d.eEx])")


def param(name):
    return name + "_" if name in KEYWORDS else name


def coerce(expr, ty):
    """integer literals where f64 is wanted: `3` -> `3.0` (Fledge converts no numbers implicitly)"""
    if "f64" in ty and "str" not in ty:
        return INT.sub(r"\1.0", expr)
    return expr


def translate_type(t):
    match t:
        case ast.Subscript(ast.Name("List"), item):
            return "[" + translate_type(item) + "]"
        case ast.Subscript(ast.Name("Dict"), ast.Tuple([k, v], _)):
            return "{" + translate_type(k) + ": " + translate_type(v) + "}"
        case ast.Subscript(ast.Name("Optional"), item):
            return translate_type(item) + "?"
        case ast.Subscript(ast.Name("Tuple"), ast.Tuple(items, _)):
            tys = {translate_type(i) for i in items}
            if len(tys) != 1:
                raise Exception("tuple of mixed types")
            return "[" + tys.pop() + "]"
        case ast.Name("int"):
            return "long"
        case ast.Name("float"):
            return "f64"
        case ast.Name("bool"):
            return "bool"
        case ast.Name("str"):
            return "str"
        case _:
            raise Exception(f"type not translated: {ast.dump(t) if t else None}")


class Translator:
    stop = ["\n}"]

    def file_ext(self):
        return "fdg"

    def __init__(self):
        self.n = 0
        self.lets: List[str] = []
        self.shows = {}

    def translate_prompt(self, name, args, returns, description):
        self.lets, self.shows, self.n = [], {}, 0
        try:
            self.arg_types = [translate_type(a.annotation) for a in args]
            self.ret = translate_type(returns)
        except Exception as e:
            print(e)
            return None
        doc = "// " + re.sub(DOC_LINE, "\n// ", description.strip()) + "\n"
        params = ", ".join(f"{param(a.arg)}: {t}" for a, t in zip(args, self.arg_types))
        return f"{doc}fn {name}({params}) -> {self.ret} {{\n"

    def test_suite_prefix_lines(self, entry_point):
        self.entry = entry_point
        return ["}", "", "fn main() {"]

    def test_suite_suffix_lines(self):
        return ["}", ""] + [f for f in self.shows.values()]

    def show(self, ty):
        """name of a generated function that gives a text form of a value of type ty"""
        if ty in self.shows:
            return self.shows[ty].split("(")[0][3:]
        name = f"_show{len(self.shows)}"
        self.shows[ty] = f"{name}(...)"  # reserve the name before recursing
        if ty.endswith("?"):
            inner = self.show(ty[:-1])
            body = f"\tif let x = v {{\n\t\treturn \"some(\" + {inner}(x) + \")\"\n\t}}\n\treturn \"none\""
        elif ty.startswith("{"):
            k, v = ty[1:-1].split(": ", 1)
            body = (f"\tvar parts: [str] = []\n\tfor k in keys(v) {{\n\t\tpush(parts, {self.show(k)}(k) + \": \" + "
                    f"{self.show(v)}(v[k]))\n\t}}\n\tsort(parts)\n\treturn \"{{\" + join(parts, \", \") + \"}}\"")
        elif ty.startswith("["):
            body = f"\treturn \"[\" + join(map(v, x => {self.show(ty[1:-1])}(x)), \", \") + \"]\""
        elif ty == "str":
            body = "\treturn \"\\\"\" + v + \"\\\"\""
        else:
            body = "\treturn str(v)"
        self.shows[ty] = f"fn {name}(v: {ty}) -> str {{\n{body}\n}}\n"
        return name

    def deep_equality(self, left, right):
        out = self.lets + [f"\tlet e{self.n}: {self.ret} = {coerce(right, self.ret)}",
                           f"\tassert {self.show(self.ret)}({left}) == {self.show(self.ret)}(e{self.n})"]
        self.lets = []
        self.n += 1
        return "\n".join(out)

    def gen_literal(self, c):
        if type(c) == bool:
            return "true" if c else "false"
        if type(c) == str:
            return quote_string(c)
        if c is None:
            return "none"
        if type(c) == float:
            r = repr(c)
            if r in ("inf", "-inf", "nan"):
                raise Exception("no literal for " + r)
            return r
        return repr(c)

    def gen_unaryop(self, op, v):
        return op + v

    def gen_var(self, v):
        return v

    def gen_list(self, l):
        return "[" + ", ".join(l) + "]"

    def gen_tuple(self, t):
        return "[" + ", ".join(t) + "]"

    def gen_dict(self, keys, values):
        return "{" + ", ".join(f"{k}: {v}" for k, v in zip(keys, values)) + "}"

    def gen_call(self, func, args):
        if func == "candidate":
            names = []
            for t, a in zip(self.arg_types, args):
                name = f"a{self.n}_{len(names)}"
                self.lets.append(f"\tlet {name}: {t} = {coerce(a, t)}")
                names.append(name)
            return f"{self.entry}(" + ", ".join(names) + ")"
        return func + "(" + ", ".join(args) + ")"

    def finalize(self, result, context):
        return result
