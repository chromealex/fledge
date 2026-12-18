"""Tokens of texts with o200k_base and cl100k_base, through tok.cjs (gpt-tokenizer in Node)."""
import json
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
_cache = {}


def _node(texts, count):
    args = ["node", os.path.join(HERE, "tok.cjs")] + (["--count"] if count else [])
    r = subprocess.run(args, input=json.dumps(texts), capture_output=True, text=True, check=True)
    return json.loads(r.stdout)


def pieces(texts):
    """{name: text} -> {name: {"o200k": [str], "cl100k": [str]}}"""
    todo = {k: v for k, v in texts.items() if ("p", v) not in _cache}
    if todo:
        for k, v in _node(todo, False).items():
            _cache[("p", todo[k])] = v
    return {k: _cache[("p", v)] for k, v in texts.items()}


def count(texts):
    """{name: text} -> {name: (o200k, cl100k)}"""
    todo = {}
    for k, v in texts.items():
        if ("c", v) not in _cache:
            todo[str(len(todo))] = v
    if todo:
        res = _node(todo, True)
        for k, v in todo.items():
            _cache[("c", v)] = tuple(res[k])
    return {k: _cache[("c", v)] for k, v in texts.items()}


def n(text, enc="o200k"):
    return count({"x": text})["x"][0 if enc == "o200k" else 1]
