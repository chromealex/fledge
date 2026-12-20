"""Check the direct SPIR-V path. The game has no GLSL translator dependency."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT.parent / "shaders" / "scale.fdg")
    parser.add_argument("--require-godot", action="store_true")
    parser.add_argument("--gpu", action="store_true", help="Require a working compute RenderingDevice")
    args = parser.parse_args()
    godot = os.environ.get("GODOT_BIN") or shutil.which("godot4") or shutil.which("godot")
    compiler = os.environ.get("FLEDGE_BIN")
    if not compiler or not Path(compiler).is_absolute() or not Path(compiler).is_file():
        raise SystemExit("Set FLEDGE_BIN to an absolute executable path")
    with tempfile.TemporaryDirectory(prefix="fledge game ") as root:
        work = Path(root)
        addon = work / "addons" / "fledge_shaders"
        addon.mkdir(parents=True)
        for script in ["runtime.gd", "spirv.gd"]:
            shutil.copyfile(ROOT / "addons" / "fledge_shaders" / script, addon / script)
        shutil.copyfile(ROOT / "examples" / "scale.gd", work / "scale.gd")
        shutil.copyfile(ROOT / "tests" / "runtime_smoke.gd", work / "runtime_smoke.gd")
        source = work / "shader folder" / "scale.fdg"
        source.parent.mkdir()
        shutil.copyfile(args.source, source)
        binary = work / "scale.spv"
        base = [compiler, "shader", source, "--target", "spirv", "--entry"]
        subprocess.run([*base, "scale", "--entry-main", "-o", binary], check=True)
        subprocess.run(["spirv-val", binary], check=True)
        asm = subprocess.check_output(["spirv-dis", binary], text=True)
        entries = [line.strip() for line in asm.splitlines() if "OpEntryPoint" in line]
        if len(entries) != 1 or not re.match(r'OpEntryPoint GLCompute %\S+ "main"', entries[0]):
            raise SystemExit(f"Unexpected entry points: {entries}")
        bad = subprocess.run([*base, "missing", "--entry-main", "-o", work / "bad.spv"],
                             capture_output=True)
        if bad.returncode == 0:
            raise SystemExit("Compiler accepted a missing entry")
        print("Validated one GLCompute main. Missing entry rejected.")
        if not godot:
            if args.gpu or args.require_godot:
                raise SystemExit("Set GODOT_BIN to a Godot 4 executable")
            print("SKIP GDScript and GPU checks (no Godot executable)")
            return
        (work / "project.godot").write_text(
            'config_version=5\n[application]\nconfig/name="Fledge runtime smoke"\n'
            '[rendering]\nrenderer/rendering_method="mobile"\n'
        )
        flags = ["--audio-driver", "Dummy"] if args.gpu else ["--headless"]
        cmd = [godot, *flags, "--path", root, "--script", "res://runtime_smoke.gd"]
        if args.gpu:
            cmd.extend(["--", "--gpu"])
        output = subprocess.check_output(cmd, text=True, timeout=90)
        print(output)
        if "Fledge runtime smoke passed" not in output:
            raise SystemExit("Godot did not finish the runtime test")
        if args.gpu and output.count("GPU readback") != 2:
            raise SystemExit("Expected GPU readback from both kernels")


if __name__ == "__main__":
    main()
