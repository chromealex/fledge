"""A small lexer for Fledge, Rust and Python that labels every character of a file with a category.

The categories say what a token of the tokenizer is spent on: keyword, type annotation, identifier,
punctuation and so on. A token takes the category of its first non-blank character; a token of only
blanks is "layout" (indentation, line breaks).
"""
import re

FDG_KW = {"fn", "struct", "enum", "test", "let", "var", "if", "else", "while", "for", "in", "return", "break",
          "continue", "assert", "true", "false", "match", "const", "use", "as", "none", "parallel", "spawn",
          "extern", "link", "pub"}
RS_KW = {"fn", "struct", "enum", "impl", "let", "mut", "if", "else", "while", "for", "in", "return", "break",
         "continue", "true", "false", "match", "const", "static", "use", "as", "pub", "mod", "crate", "self",
         "Self", "super", "where", "type", "trait", "dyn", "ref", "move", "loop", "unsafe", "extern", "async",
         "await", "Some", "None", "Ok", "Err"}
PY_KW = {"def", "class", "if", "elif", "else", "while", "for", "in", "return", "break", "continue", "True", "False",
         "None", "and", "or", "not", "is", "import", "from", "as", "with", "try", "except", "finally", "raise",
         "lambda", "pass", "global", "nonlocal", "yield", "assert", "del"}
FDG_TYPES = {"int", "long", "u64", "i128", "u128", "f64", "f32", "bool", "str", "ptr", "i8", "i16", "u8", "u16",
             "u32", "i32", "i64", "ulong", "double", "float", "byte", "sbyte", "short", "ushort", "uint"}
RS_TYPES = {"i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64",
            "bool", "char", "str", "String", "Vec", "HashMap", "HashSet", "BTreeMap", "Option", "Result", "Box"}

# names of the categories, in the order of the tables
CATS = ["comment", "string", "number", "keyword", "type", "identifier", "call", "field", "braces", "parens",
        "brackets", "comma", "colon", "dot", "operator", "arrow", "rust-sigil", "layout"]


def lang_of(path):
    return {"fdg": "fdg", "rs": "rs", "py": "py"}[path.rsplit(".", 1)[1]]


def lex(src, lang):
    """Returns (cats, words): a category per character, and for keywords the keyword per character."""
    n = len(src)
    cats = ["layout"] * n
    words = [None] * n
    kw = {"fdg": FDG_KW, "rs": RS_KW, "py": PY_KW}[lang]
    tys = {"fdg": FDG_TYPES, "rs": RS_TYPES, "py": set()}[lang]
    i = 0

    def mark(a, b, c, w=None):
        for k in range(a, b):
            cats[k] = c
            words[k] = w

    while i < n:
        c = src[i]
        if c in " \t\r\n":
            i += 1
            continue
        # comments
        if (lang != "py" and src.startswith("//", i)) or (lang == "py" and c == "#"):
            j = src.find("\n", i)
            j = n if j < 0 else j
            mark(i, j, "comment")
            i = j
            continue
        if lang == "rs" and src.startswith("/*", i):
            j = src.find("*/", i)
            j = n if j < 0 else j + 2
            mark(i, j, "comment")
            i = j
            continue
        if lang == "rs" and src.startswith("#[", i):
            j = src.find("]", i)
            mark(i, j + 1, "rust-sigil")
            i = j + 1
            continue
        # strings
        m = None
        if lang == "py":
            m = re.compile(r'[rbfuRBFU]{0,2}("""|\'\'\'|"|\')').match(src, i)
        elif lang == "rs":
            m = re.compile(r'b?r#*"|b?"|b\'').match(src, i)
        else:
            m = re.compile(r'(\$@|@\$|\$|@)?"').match(src, i)
        if m and (lang != "py" or m.group(0)[-1] in "\"'"):
            q = m.group(0)
            j = m.end()
            if lang == "py":
                close = m.group(1)
                raw = "r" in q.lower()
                while j < n and not src.startswith(close, j):
                    j += 2 if (src[j] == "\\" and not raw) else 1
                j += len(close)
            elif lang == "rs":
                if "r" in q:
                    hashes = q.count("#")
                    close = '"' + "#" * hashes
                    j = src.find(close, j)
                    j = n if j < 0 else j + len(close)
                else:
                    close = "'" if q.endswith("'") else '"'
                    while j < n and src[j] != close:
                        j += 2 if src[j] == "\\" else 1
                    j += 1
            else:
                verbatim = "@" in q
                while j < n:
                    if verbatim and src.startswith('""', j):
                        j += 2
                        continue
                    if src[j] == '"':
                        break
                    j += 2 if (src[j] == "\\" and not verbatim) else 1
                j += 1
            mark(i, min(j, n), "string")
            i = j
            continue
        # character literals 'a' '\n' (not Rust lifetimes 'a without a closing quote)
        if c == "'" and lang != "py":
            m = re.compile(r"'(\\.|[^'\\])'").match(src, i)
            if m:
                mark(i, m.end(), "string")
                i = m.end()
                continue
            if lang == "rs":
                m = re.compile(r"'[A-Za-z_]\w*").match(src, i)
                mark(i, m.end(), "rust-sigil")
                i = m.end()
                continue
        if c.isdigit():
            m = re.compile(r"0[xXbBoO][0-9A-Fa-f_]+|\d[\d_]*(\.\d[\d_]*)?([eE][+-]?\d+)?([iuf]\d+|usize|isize)?").match(src, i)
            mark(i, m.end(), "number")
            i = m.end()
            continue
        if c.isalpha() or c == "_":
            m = re.compile(r"[A-Za-z_]\w*").match(src, i)
            w = m.group(0)
            j = m.end()
            if w in kw:
                cat = "keyword"
            elif w in tys:
                cat = "type"
            else:
                rest = src[j:j + 2]
                prev = src[:i].rstrip()[-1:] if i else ""
                if lang == "rs" and (src.startswith("!(", j) or src.startswith("![", j)):
                    cat = "call"
                elif rest.startswith("("):
                    cat = "call"
                elif prev == ".":
                    cat = "field"
                else:
                    cat = "identifier"
            mark(i, j, cat, w if cat == "keyword" else None)
            i = j
            continue
        # punctuation
        three, two = src[i:i + 3], src[i:i + 2]
        for op in (three, two, c):
            if op in ("->", "=>"):
                mark(i, i + 2, "arrow")
                i += 2
                break
            if len(op) > 1 and op in ("<<=", ">>=", "...", "..=", "&&", "||", "==", "!=", "<=", ">=", "+=", "-=",
                                       "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "..", "??", "**", "//", ":="):
                mark(i, i + len(op), "operator")
                i += len(op)
                break
            if op == "::" and lang == "rs":
                mark(i, i + 2, "rust-sigil")
                i += 2
                break
            if len(op) == 1:
                cat = {"{": "braces", "}": "braces", "(": "parens", ")": "parens", "[": "brackets",
                       "]": "brackets", ",": "comma", ":": "colon", ".": "dot", ";": "rust-sigil"}.get(op, "operator")
                if lang == "rs" and op in "&" and not (i and src[i - 1] in " \t" and src[i + 1:i + 2] in " \t"):
                    cat = "rust-sigil"  # a borrow, not "and"
                if lang == "rs" and op in "?" :
                    cat = "operator"
                mark(i, i + 1, cat)
                i += 1
                break
    if lang in ("fdg", "rs"):
        mark_types(src, cats, lang)
    return cats, words


def _type_end(src, j, stop, lang="fdg"):
    """End of a type that starts at j: up to a stop character at bracket depth 0."""
    depth = 0
    n = len(src)
    while j < n:
        ch = src[j]
        if src.startswith("->", j):
            j += 2
            continue
        if ch in "<>" and lang != "rs":
            j += 1
            continue
        if ch in "([<{" and not (ch == "{" and depth == 0 and "{" in stop):
            depth += 1
        elif ch in ")]>}":
            if depth == 0:
                break
            depth -= 1
        elif depth == 0 and (ch in stop or ch == "\n"):
            break
        j += 1
    return j


def mark_types(src, cats, lang):
    """Marks type annotations as "type": `: T` of parameters, fields and let/var, `-> T` of functions."""
    def mark(a, b):
        for k in range(a, b):
            if cats[k] not in ("comment", "string"):
                cats[k] = "type"
    # parameters and the result of functions (also fn types inside types)
    for m in re.finditer(r"\bfn\s+\w*\s*(\[[^\]]*\]|<[^>]*>)?\s*\(", src):
        j = m.end()
        depth = 1
        k = j
        while k < len(src) and depth:
            if src[k] in "([":
                depth += 1
            elif src[k] in ")]":
                depth -= 1
            k += 1
        params = src[j:k - 1]
        off = j
        for pm in re.finditer(r"(\w+)\s*:\s*", params):
            a = off + pm.end() - (len(pm.group(0)) - len(pm.group(1)))
            e = _type_end(src, off + pm.end(), ",)", lang)
            mark(a, e)
        mm = re.compile(r"\s*->\s*").match(src, k)
        if mm:
            e = _type_end(src, mm.end(), "{", lang)
            mark(k, e)
    # struct fields
    for m in re.finditer(r"\bstruct\s+\w+[^{\n;]*\{", src):
        depth, k = 1, m.end()
        while k < len(src) and depth:
            depth += {"{": 1, "}": -1}.get(src[k], 0)
            k += 1
        body = src[m.end():k - 1]
        for fm in re.finditer(r"(?m)^\s*(pub\s+)?(\w+)\s*(:)\s*", body):
            a = m.end() + fm.start(3)
            e = _type_end(src, m.end() + fm.end(), ",\n}", lang)
            mark(a, e)
    # let / var annotations
    for m in re.finditer(r"\b(let|var|const|static)\s+(mut\s+)?\w+\s*(:)\s*", src):
        e = _type_end(src, m.end(), "=;", lang)
        mark(m.start(3), e)
    if lang == "rs":
        for m in re.finditer(r"::<", src):
            e = _type_end(src, m.end(), ">", lang)
            mark(m.start(), e + 1)
