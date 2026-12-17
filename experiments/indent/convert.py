#!/usr/bin/env python3
"""Fledge <-> indentation variant (an experiment; the language itself is unchanged).

  convert.py to-indent [--colon] [--indent 4|2|tab] FILE...   # braces -> indentation, to stdout or -o
  convert.py to-braces FILE...                                 # indentation -> braces
  convert.py roundtrip FILE...                                 # check braces -> indent -> braces

Indent variant (default, no colon): a statement block opens with a line break and a deeper indent.
- `if x {` at the end of a line loses ` {`; a line that is only `}` disappears;
  `} else {` becomes `else`, `} else if c {` becomes `else if c`, `} else e {` becomes `else e`.
- Only blocks of fn, struct, enum, test, if, else, while, for, match and match arms (`=> {`) are
  converted, and only when the block has a body and its `}` stands alone. Everything else stays as it
  is: one-line blocks `if x { return 1 }`, struct and map literals, lambda blocks `x => {...})`.
Back to braces: a line opens a block when the next non-blank line is indented deeper and the line
does not end with an open bracket, a comma or a binary operator (Fledge's own continuation rule).
"""
import re
import sys

KEYWORDS = ("fn", "struct", "enum", "test", "if", "else", "while", "for", "match")
BINOPS = ("||", "&&", "==", "!=", "<=", ">=", "<", ">", "??", "|", "^", "&", "<<", ">>",
          "+", "-", "*", "/", "%", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=",
          ">>=", ".", "->")


def scan(line):
    """Return (code, comment, braces): code without the // comment, the comment (with the spaces
    before it), and positions of { and } outside strings and char literals."""
    braces = []
    i, n = 0, len(line)
    while i < n:
        c = line[i]
        if c == '"':
            i += 1
            while i < n and line[i] != '"':
                i += 2 if line[i] == "\\" else 1
        elif c == "'":
            # 'a' or '\n'
            if i + 1 < n and line[i + 1] == "\\":
                i += 3
            else:
                i += 2
        elif line.startswith("//", i):
            j = i
            while j > 0 and line[j - 1] == " ":
                j -= 1
            return line[:j], line[j:], braces
        elif c in "{}()[]":
            braces.append((i, c))
        i += 1
    return line, "", braces


def indent_of(line):
    return len(line) - len(line.lstrip(" \t"))


def is_block_header(code):
    s = code.strip()
    if s.endswith("=> {"):
        return True
    word = re.match(r"[A-Za-z_]+", s.lstrip("} "))
    if word and word.group(0) in KEYWORDS:
        return True
    return re.search(r"\bmatch\b[^{]*\{$", s) is not None


def to_indent(text, colon=False):
    lines = text.split("\n")
    # match braces over the whole file
    pairs = {}      # (line, col) of { -> (line, col) of }
    stack = []
    for ln, line in enumerate(lines):
        _, _, braces = scan(line)
        for col, c in braces:
            if c in "()[]":
                continue
            if c == "{":
                stack.append((ln, col))
            elif stack:
                pairs[stack.pop()] = (ln, col)
    drop = set()        # line numbers to delete (lone })
    head = {}           # line -> new text of a header line
    for (ol, oc), (cl, cc) in pairs.items():
        line = lines[ol]
        code, comment, _ = scan(line)
        if oc != len(code) - 1 or cl == ol:
            continue
        if not is_block_header(code):
            continue
        cline = lines[cl]
        ccode, ccomment, _ = scan(cline)
        cs = ccode.strip()
        if indent_of(cline) != indent_of(line) or not cs.startswith("}") or ccomment:
            continue
        if not (cs == "}" or re.fullmatch(r"\} else\b.*\{", cs)):
            continue
        body = [l for l in lines[ol + 1:cl] if l.strip()]
        if not body or any(indent_of(l) <= indent_of(line) for l in body):
            continue
        if code.strip().startswith("}") and ol not in head:
            continue  # its `} else` line was not converted for the if before it
        new = (head.get(ol, code))[:-1].rstrip(" ")
        head[ol] = new + (":" if colon else "") + comment
        if cs == "}":
            drop.add(cl)
        else:
            head[cl] = ccode  # `} else ... {`, finished when its own block is handled
    out = []
    for ln, line in enumerate(lines):
        if ln in drop:
            continue
        if ln in head:
            h = head[ln]
            s = h.lstrip(" \t")
            if s.startswith("} else"):
                h = h[:indent_of(h)] + s[2:]
            out.append(h)
        else:
            out.append(line)
    # an `} else {` whose block was not converted keeps its braces: make sure nothing is half done
    return "\n".join(out)


def continues(code):
    s = code.rstrip()
    if not s:
        return True
    if s.endswith("=>"):
        return False
    if s[-1] in "([{,":
        return True
    for op in sorted(BINOPS, key=len, reverse=True):
        if s.endswith(op):
            # `T?` / `T!` types and unary ops are not continuations; `??` is
            return True
    return False


def to_braces(text):
    return to_braces_map(text)[0]


def to_braces_map(text):
    """Like to_braces; also gives, for each output line, the input line (1-based) it comes from."""
    lines = text.split("\n")
    nxt = [None] * len(lines)  # index of the next non-blank line
    last = None
    for i in range(len(lines) - 1, -1, -1):
        nxt[i] = last
        if lines[i].strip():
            last = i
    out = []
    orig = []
    stack = []  # (indent, indent string) of open blocks
    brackets = []  # open ( [ { of expressions, carried over line ends
    for i, line in enumerate(lines):
        if not line.strip():
            out.append(line)
            orig.append(i + 1)
            continue
        ind = indent_of(line)
        code, comment, marks = scan(line)
        for _, c in marks:
            if c in "([{":
                brackets.append(c)
            elif brackets:
                brackets.pop()
        in_expr = bool(brackets) and brackets[-1] in "(["
        s = code.strip()
        if s.endswith(":"):
            s = s[:-1]
        closers = []
        while stack and stack[-1][0] >= ind:
            closers.append(stack.pop())
        # closers go right after the last non-blank line already written
        k = len(out)
        while k > 0 and not out[k - 1].strip():
            k -= 1
        merged = False
        if closers and (s == "else" or s.startswith("else ")) and closers[-1][0] == ind:
            inner = closers[:-1]
            out[k:k] = [ws + "}" for _, ws in inner]
            orig[k:k] = [orig[k - 1] if k else 1] * len(inner)
            merged = True
        else:
            out[k:k] = [ws + "}" for _, ws in closers]
            orig[k:k] = [orig[k - 1] if k else 1] * len(closers)
        is_head = nxt[i] is not None and indent_of(lines[nxt[i]]) > ind and not continues(code) \
            and not s.startswith("//") and not in_expr
        if is_head:
            if code.endswith(":"):
                code = code[:-1]
            code = code + " {"
            stack.append((ind, line[:ind]))
        if merged:
            code = line[:ind] + "} " + code.lstrip(" \t")
        out.append(code + comment)
        orig.append(i + 1)
    k = len(out)
    while k > 0 and not out[k - 1].strip():
        k -= 1
    out[k:k] = [ws + "}" for _, ws in reversed(stack)]
    orig[k:k] = [orig[k - 1] if k else 1] * len(stack)
    return "\n".join(out), orig


def reindent(text, style):
    """Change the 4-space indentation to 2 spaces or tabs (counting only)."""
    if style == "4":
        return text
    out = []
    for line in text.split("\n"):
        n = len(line) - len(line.lstrip(" "))
        lev, rest = divmod(n, 4)
        unit = "\t" if style == "tab" else "  "
        out.append(unit * lev + " " * rest + line[n:])
    return "\n".join(out)


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    cmd, args = argv[1], argv[2:]
    colon = "--colon" in args
    style = "4"
    if "--indent" in args:
        style = args[args.index("--indent") + 1]
        args.remove("--indent")
        args.remove(style)
    outp = None
    if "-o" in args:
        outp = args[args.index("-o") + 1]
        args.remove("-o")
        args.remove(outp)
    files = [a for a in args if not a.startswith("--")]
    bad = 0
    for f in files:
        text = open(f).read()
        if cmd == "to-indent":
            res = reindent(to_indent(text, colon), style)
        elif cmd == "to-braces":
            res = to_braces(text)
        elif cmd == "roundtrip":
            for c in (False, True):
                back = to_braces(to_indent(text, c))
                if back != text:
                    bad += 1
                    print(f"DIFF {f} colon={c}")
            continue
        else:
            print(__doc__)
            return 2
        if outp:
            open(outp, "w").write(res)
        else:
            sys.stdout.write(res)
    if cmd == "roundtrip":
        print(f"{len(files) - bad if bad <= len(files) else 0} files ok, {bad} differences")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
