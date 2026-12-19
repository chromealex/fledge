#!/usr/bin/env python3
"""Fuzzer of the decoders of the standard modules (json, csv, regex, url, encoding, html, unicode, toml/.env).

    decfuzz.py [--hours 1] [--seed N] [--out DIR] [--fledge PATH] [--batch 300]

tools/difffuzz/decoders.fdg reads many inputs from standard input and prints what each decoder makes of them.
Each batch of mutated inputs runs in the JIT, the bytecode VM, the closure interpreter, a release build and a
release build with AddressSanitizer and UBSan. All must print the same; the sanitizers must stay quiet.
Findings go to OUT/findings/; statistics to OUT/stats.jsonl.
"""
import argparse
import hashlib
import json
import os
import random
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import clock  # noqa: E402
from parsefuzz import mutate  # noqa: E402
from run import outcome, fault_env, ASAN_OPTIONS, ENV  # noqa: E402

SEEDS = {
    "json": ['{"a":[1,2.5e3,-0,"x\\u00e9\\ud83d\\ude00"],"b":null,"c":[1.5],"d":true}', '[1,2,3,9223372036854775807,-9223372036854775808]',
             '{"a":{"b":[{"c":{}}]}}', '"\\"\\\\\\/\\b\\f\\n\\r\\t"', '[1e308,1e-320,123456789012345678901234567890]', '{"b":"x","a":1,"c":[],"d":false}',
             '[[[[[[[[[[[[[[[[[[[[1]]]]]]]]]]]]]]]]]]]', '{"a":1,"a":2}', ' \t\n[ 1 , 2 ] ', '{"\\ud800":"\\udc00"}', '0.1', '-', '[01]', '{"x":tru}'],
    "csv": ['a,b,c\n1,2,3\n', '"a ""q"" b",c\r\n"multi\nline",\n', 'x,"y\n', ',,,\n\n\n,', '"a"b,c', 'é,😀\r\n\r\n', 'a\rb,c'],
    "regex": ['(a+)(b)?\x03xaab ab', '(?i)ÉTÉ\x03été ÉTÉ', '^(?P<y>\\d{4})-(\\d\\d)$\x032024-01', '\\b\\w+\\b\x03hi there', '(a|ab)(c|bcd)(d*)\x03abcd',
              '[[:alpha:]]+|\\s\x03ab 12 cd', '(?m)^x.$\x03xa\nxb\nyc', '(?s)a.*?b\x03a\nb a\nb', 'x*\x03aaa', '\\x{263A}+\x03☺☺', '[^a-c]+\x03abcdefabc',
              'a{2,3}?\x03aaaa', '(?:a|b)*c\x03ababc', '\\B.\x03ab cd', '()\x03ab', '(a*)*\x03b', '.\x03\xff\xfe'],
    "url": ['https://Example.com:8080/a%20b/c?q=fledge+lang&page=2#top', 'http://u:p@[::1]:80/x', 'mailto:a@b.c', 'ftp://h/%zz', 'https://h:99999/',
            'a=1&b=x+y&a=3', 'HTTP://H.COM/./a/../b?#', '//host/p', 'file:///etc/passwd', 'http://h/%E2%82%AC', 'http://[::ffff:1.2.3.4]:0/'],
    "base64": ['aGk=', 'aGk', 'YWJj\nZA==', '_-8', '6869', 'ZZ', '====', 'AAAA' * 20, '00ff10Ab'],
    "html": ['<p>{{a}}</p>', '{{#a}}yes {{a}}{{/a}}{{^b}}no{{/b}}', '{{{a}}}|{{ a }}', '{{c}}', '{{#a}}x', '{{/a}}', '{{', '}}{{a}}{{{', '{{#a}}{{#b}}{{/b}}{{/a}}'],
    "unicode": ['Straße é', 'ΟΔΟΣ', 'e\u0301', '日本語😀', '\xff\xfe abc', 'ǅ', 'İ', 'ﬃ', '\u0300\u0300a', 'ᾳ'],
    "toml": ['a = 1\n[b]\nc = "x"\n', 'x = [1, 2,\n 3]\n[[t]]\nn = 1\n[[t]]\nn = 2\n', "s = '''raw\nline'''\nd = 0x1F\n", 'q."a.b" = { x = 1, y = [true] }\n',
             'PORT=8080\nexport NAME="a\\nb"\n# c\nX=\'raw\'\n', 'f = inf\ng = -nan\nh = 1_000.5e3\n', 'a.b.c = 1\na.b = 2\n', 'x = """\nmulti "q" \\u00e9\n"""\n'],
}
DICT = {
    "json": ['{', '}', '[', ']', '"', '\\u', '\\ud83d', ':', ',', 'null', 'true', '-', 'e+', '.', '0', '1e999', ' '],
    "csv": [',', '"', '""', '\n', '\r\n', '\r'],
    "regex": ['(', ')', '*', '+', '?', '{2,', '}', '[', ']', '^', '$', '|', '\\', '\\d', '\\b', '(?i)', '(?P<n>', '[:alpha:]', '.', '\x03', '{1000}', '*?'],
    "url": ['%', '%2', '@', ':', '/', '..', '?', '#', '[', ']', '&', '=', '+', ' '],
    "base64": ['=', '+', '/', '-', '_', '\n', 'A'],
    "html": ['{{', '}}', '{{{', '}}}', '{{#', '{{/', '{{^', ' '],
    "unicode": ['\xc3', '\xe2\x82', '\u0301', 'ß', 'Σ', '\U0001F600', '\x00'],
    "toml": ['=', '[', ']', '[[', '"', "'", '"""', "'''", '\n', '.', '{', '}', ',', '#', 'export ', '0x', '_'],
}


def make_input(r, kind):
    base = r.choice(SEEDS[kind]).encode("utf-8", "surrogateescape")
    if r.random() < 0.2:
        return base
    pool = [s.encode("utf-8", "surrogateescape") for s in SEEDS[kind]]
    import parsefuzz
    saved = parsefuzz.TOKENS
    parsefuzz.TOKENS = DICT[kind]
    try:
        data = mutate(r, base, pool)
    finally:
        parsefuzz.TOKENS = saved
    return data.replace(b"\x01", b"")[:4000]


def sh(cmd, inp, env, timeout=120):
    return clock.run(cmd, inp, timeout, env)


def build(f, work):
    src = os.path.join(HERE, "decoders.fdg")
    rel, c, asan = os.path.join(work, "rel"), os.path.join(work, "dec.c"), os.path.join(work, "asan")
    subprocess.run([f, "build", "--release", "--emit-c", c, src, "-o", rel], check=True, capture_output=True, env=ENV)
    subprocess.run(["clang", "-O1", "-g", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-w", "-fsanitize=address,undefined",
                    "-fno-sanitize-recover=all", c, "-o", asan, "-lm", "-pthread"], check=True, capture_output=True)
    fast = os.path.join(work, "fast")
    subprocess.run([f, "build", src, "-o", fast], check=True, capture_output=True, env=ENV)
    env = fault_env()
    return {
        "jit": ([f, "run", src], env),
        "vm": ([f, "run", "--interpret", src], env),
        "tree": ([f, "run", "--interpret", src], dict(env, FLEDGE_TREE="1")),
        "fast": ([fast], env),
        "release": ([rel], env),
        "noasm": ([rel], dict(env, FLEDGE_NO_ASM="1")),
        "asan": ([asan], dict(env, ASAN_OPTIONS=ASAN_OPTIONS, UBSAN_OPTIONS="print_stacktrace=1:halt_on_error=1")),
    }


def check(modes, inp):
    """Modes whose outcome differs from the JIT's, with the outcomes."""
    res = {m: outcome(*sh(cmd, inp, env)) for m, (cmd, env) in modes.items()}
    for m, o in res.items():
        if o[0] == "timeout":  # under load; a decoder that really hangs does it again in six times the time
            cmd, env = modes[m]
            res[m] = outcome(*sh(cmd, inp, env, 720))
    ref = res["jit"]
    bad = [m for m, o in res.items() if o != ref or o[0] in ("crash", "timeout")]
    return bad, res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hours", type=float, default=1.0)
    ap.add_argument("--active", action="store_true", help="--hours is active time (see clock.py), not wall-clock time")
    ap.add_argument("--seed", type=int, default=int(time.time()))
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "decfuzz"))
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    ap.add_argument("--batch", type=int, default=300)
    args = ap.parse_args()
    os.nice(10)
    os.makedirs(os.path.join(args.out, "findings"), exist_ok=True)
    work = tempfile.mkdtemp(prefix="decfz-")
    modes = build(os.path.abspath(args.fledge), work)
    r = random.Random(args.seed)
    clock.start()
    began = time.time()
    stats = {"inputs": 0, "batches": 0, "findings": 0, "start": time.time()}
    last = time.time()
    while clock.goes_on(args.hours, not args.active, began):
        items = []
        for _ in range(args.batch):
            k = r.choice(list(SEEDS))
            items.append(k.encode() + b"\x02" + make_input(r, k))
        inp = b"\x01\x01".join(items)
        bad, res = check(modes, inp)
        stats["inputs"] += len(items)
        stats["batches"] += 1
        if bad:
            # find the single input that shows it
            one = None
            for it in items:
                b2, res2 = check({m: modes[m] for m in set(bad) | {"jit"}}, it)
                if b2:
                    one, bad, res = it, b2, res2
                    break
            data = one or inp
            h = hashlib.sha1(data).hexdigest()[:10]
            with open(os.path.join(args.out, "findings", f"{'-'.join(bad)}-{h}.in"), "wb") as fh:
                fh.write(data)
            with open(os.path.join(args.out, "findings", f"{'-'.join(bad)}-{h}.txt"), "w") as fh:
                for m, o in res.items():
                    fh.write(f"== {m}: {repr(o)[:3000]}\n")
            stats["findings"] += 1
        if time.time() - last > 60:
            with open(os.path.join(args.out, "stats.jsonl"), "a") as fh:
                fh.write(json.dumps(dict(stats, now=time.time(), seconds=clock.active())) + "\n")
            last = time.time()
    with open(os.path.join(args.out, "stats.jsonl"), "a") as fh:
        fh.write(json.dumps(dict(stats, now=time.time(), seconds=clock.active())) + "\n")


if __name__ == "__main__":
    main()
