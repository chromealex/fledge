"""Test the compute toolchain and, when available, the installed Godot plugin."""
import argparse
import configparser
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PLUGIN = ROOT / "addons" / "fledge_shaders"


def tool(variable, default):
    name = os.environ.get(variable) or default
    path = shutil.which(name)
    if not path:
        raise SystemExit(f"Cannot find {name}. Set {variable} to the executable.")
    return str(Path(path).absolute())


def run(*args, **kwargs):
    return subprocess.run(args, check=True, timeout=60, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT.parent / "shaders" / "scale.fdg")
    parser.add_argument("--require-godot", action="store_true")
    args = parser.parse_args()
    godot = os.environ.get("GODOT_BIN") or shutil.which("godot4") or shutil.which("godot")
    fledge = tool("FLEDGE_BIN", "fledge")
    cross = tool("SPIRV_CROSS_BIN", "spirv-cross")
    validator = tool("GLSLANG_VALIDATOR_BIN", "glslangValidator")
    cfg = configparser.ConfigParser()
    cfg.read(PLUGIN / "plugin.cfg")
    assert (PLUGIN / cfg["plugin"]["script"].strip('"')).is_file()
    with tempfile.TemporaryDirectory(prefix="fledge godot ") as root:
        work = Path(root)
        shutil.copytree(PLUGIN, work / "addons" / PLUGIN.name)
        source = work / "shader folder" / "scale.fdg"
        source.parent.mkdir()
        shutil.copyfile(args.source, source)
        binary = work / "example.spv"
        glsl = work / "shader.comp"
        checked = work / "checked.spv"
        run(fledge, "shader", source, "--target", "spirv", "--entry", "scale", "-o", binary)
        run("spirv-val", binary)
        run(cross, binary, "--vulkan-semantics", "--version", "450", "--stage", "comp",
            "--entry", "scale", "--output", glsl)
        text = glsl.read_text()
        assert text.startswith("#version 450\n") and "void main(" in text
        assert "local_size_x = 4" in text and "set = 0, binding = 0" in text
        run(validator, "-V", "-S", "comp", glsl, "-o", checked)
        run("spirv-val", checked)
        print("Fledge → SPIR-V → GLSL 450 → SPIR-V passed")
        if not godot:
            if args.require_godot:
                raise SystemExit("Set GODOT_BIN to a Godot 4 editor executable")
            print("SKIP editor and GDScript checks (no Godot executable)")
            return
        (work / "project.godot").write_text(
            'config_version=5\n[application]\nconfig/name="Fledge smoke"\n'
            '[editor_plugins]\nenabled=PackedStringArray("res://addons/fledge_shaders/plugin.cfg")\n'
        )
        shutil.copyfile(ROOT / "tests" / "smoke.gd", work / "smoke.gd")
        env = dict(os.environ, FLEDGE_BIN=fledge, SPIRV_CROSS_BIN=cross,
                   GLSLANG_VALIDATOR_BIN=validator)
        cmd = [godot, "--headless", "--path", work]
        run(*cmd, "--editor", "--quit-after", "5", env=env)
        result = run(*cmd, "--script", "res://smoke.gd", env=env, stdout=subprocess.PIPE, text=True)
        print(result.stdout)
        if "Fledge Godot smoke passed" not in result.stdout:
            raise SystemExit("Godot did not finish the smoke test")


if __name__ == "__main__":
    main()
