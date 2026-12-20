"""Verify the plugin layout and run the real Fledge CLI without requiring Unreal Engine."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def matches(hlsl, entry):
    # The editor rejects ambiguous output even when the CLI reports success.
    entries = [line for line in hlsl.splitlines() if line.startswith("// ") and ": dxc " in line]
    return (len(entries) == 1 and " -T cs_" in entries[0] and entries[0].endswith(" -E " + entry)
            and "[numthreads(" in hlsl and "void " + entry + "(" in hlsl)


def main():
    root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fledge", required=True, type=Path, help="Absolute path of a trusted compiler")
    parser.add_argument("--source", type=Path, default=root.parents[1] / "shaders/scale.fdg")
    args = parser.parse_args()
    require(args.fledge.is_absolute() and args.fledge.is_file(), "Pass an absolute --fledge executable path")
    require(args.source.is_file(), f"Missing sample: {args.source}")
    desc = json.loads((root / "FledgeShaders.uplugin").read_text(encoding="utf-8"))
    modules = {m["Name"]: m for m in desc["Modules"]}
    require(modules["FledgeShaders"]["LoadingPhase"] == "PostConfigInit", "Mapping must load early")
    for name, module in modules.items():
        require(module["Type"] == "Editor", f"{name} must be editor-only")
        require((root / "Source" / name / (name + ".Build.cs")).is_file(), f"Missing module {name}")
    require((root / "Shaders/Private/FledgePlatform.ush").is_file(), "Missing shader include")
    with tempfile.TemporaryDirectory(prefix="Fledge shader test ") as work:
        source = Path(work) / "scale input.fdg"
        source.write_bytes(args.source.read_bytes())
        subprocess.run([str(args.fledge), "test", str(source)], check=True)
        for entry in ("scale", "stretch"):
            if entry != "scale":
                source.write_text(source.read_text(encoding="utf-8").replace("scale(", "stretch("), encoding="utf-8")
            output = Path(work) / (entry + " output.tmp")
            command = [str(args.fledge), "shader", str(source), "--target", "hlsl", "--entry", entry, "-o", str(output)]
            subprocess.run(command, check=True)
            text = output.read_text(encoding="utf-8")
            require(matches(text, entry), "Wrong compute entry")
            require(not matches(text, "missing"), "Unknown entry accepted")
            require(not matches(text + "\n" + text, entry), "Multiple compute entries accepted")
            require(not matches(text.replace("cs_", "ps_"), entry), "Pixel stage accepted")
            require(re.search(r"\[numthreads\(4,\s*1,\s*1\)\]", text), "Expected four threads")
            require("RWByteAddressBuffer " + entry + "_values" in text, "Unexpected buffer binding")
            require(".Load(" in text and ".Store(" in text and "* 2.0" in text, "Missing scale operation")
    print("FledgeShaders layout and HLSL checks passed")


if __name__ == "__main__":
    main()
