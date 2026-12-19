#!/usr/bin/env python3
"""Builds the HumanEval prompts and tests of MultiPL-E for Fledge, Python, Rust and TypeScript into prompts/<lang>.json,
with MultiPL-E's own generic translator and translators (upstream/repo/dataset_builder) plus humaneval_to_fdg.py.
Settings as MultiPL-E's "transform" variation (doctests translated to the target language), terms verbatim.
Run with python3 -I (upstream code is read from its directory, not run as scripts)."""
import importlib, json, os, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DB = HERE / "upstream" / "repo" / "dataset_builder"
os.chdir(DB)  # generic_translator reads terms.csv from the current directory
sys.path.insert(0, str(HERE))
sys.path.insert(1, str(DB))
import generic_translator as g  # noqa: E402

LANGS = {"fdg": "humaneval_to_fdg", "py": "humaneval_to_py", "rs": "humaneval_to_rs", "ts": "humaneval_to_ts"}
files = g.list_originals("originals-with-cleaned-doctests")
(HERE / "prompts").mkdir(exist_ok=True)
for lang, mod in LANGS.items():
    tr = importlib.import_module(mod).Translator()
    out = []
    for n in sorted(files):
        r = g.translate_prompt_and_tests(files[n], tr, "transform", "verbatim")
        if r:
            out.append({"name": files[n].stem, "prompt": r[0], "tests": r[1], "stop": g.get_stop_from_translator(tr)})
    json.dump(out, open(HERE / "prompts" / f"{lang}.json", "w"), indent=1, ensure_ascii=False)
    print(lang, len(out), "of", len(files))
