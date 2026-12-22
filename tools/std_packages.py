#!/usr/bin/env python3
"""Stage standalone packages from the standard modules. Never tag or publish them."""
import argparse
from pathlib import Path
import re
import shutil

ROOT = Path(__file__).resolve().parents[1]
# Only modules tested as user code, without special handling for a built-in module name.
MODULES = {"html": "html_test", "url": "url_test", "fixed": "fixed_point", "vector": "std_vector"}


def stage(directory, version):
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
        raise ValueError("use a package version such as 0.1.0")
    packages = {}
    for name, test in MODULES.items():
        package = "fledge_" + name
        source = (ROOT / "std" / (name + ".fdg")).read_text(encoding="utf-8")
        if re.search(r"^\s*(?:extern|link|use)\s", source, re.M):
            raise ValueError(f"{name} has dependencies. Check them before packaging.")
        spec = (ROOT / "spec/modules" / (name + ".md")).read_text(encoding="utf-8")
        doc = spec.split("\n", 1)[1].replace("use " + name, f"use {package} as {name}")
        suite = (ROOT / "tests/ok" / (test + ".fdg")).read_text(encoding="utf-8")
        suite, count = re.subn(rf"^use {name}$", f"use {package} as {name}", suite, flags=re.M)
        if count != 1:
            raise ValueError(f"expected one import of {name} in {test}")
        short = "Short forms work only with the built-in module: here write the full name, `fixed.q32_sqrt(x)`.\n" if "is short for" in doc else ""
        packages[name] = {
            "fledge.toml": f'[package]\nname = "{package}"\nversion = "{version}"\ncapabilities = ""\n',
            package + ".fdg": source,
            "checks.fdg": suite.replace(f"tests/ok/{test}.fdg", "checks.fdg"),
            "README.md": f"""# {package}

An independently versioned copy of the [{name} module](https://github.com/chromealex/fledge/tree/main/std).
This package has no external dependencies and requests no capabilities.

Install with `fledge add {package}`. Import with `use {package} as {name}` to use the examples below.
The built-in module remains available with `use {name}` in programs without the package import.
Types declared by the two copies are distinct. Run `fledge test checks.fdg` in this repository.
{short}
## API
{doc}""",
        }
    directory.mkdir(parents=True)
    for name, files in packages.items():
        dest = directory / ("fledge-" + name)
        dest.mkdir()
        shutil.copyfile(ROOT / "LICENSE", dest / "LICENSE")
        (dest / ".gitattributes").write_bytes(b"* text=auto eol=lf\n")
        for path, body in files.items():
            (dest / path).write_bytes(body.encode("utf-8"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="a new directory")
    parser.add_argument("version")
    args = parser.parse_args()
    stage(args.directory, args.version)
