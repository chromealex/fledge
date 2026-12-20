#!/bin/bash
# Build the isolated Standard comparison and any optional local ShaderLab pairs.
set -eu
: "${UNITY_EDITOR:?Set UNITY_EDITOR to a Unity 6 executable with Mac build support}"

cd "$(dirname "$0")/../../../.."
d="${CARGO_TARGET_DIR:-target}"
project="$d/metal/player"
mkdir -p "$project/Assets/Editor" "$project/Assets/Plugins" "$project/Assets/Resources" "$project/Packages" "$project/ProjectSettings" "$project/Output"
project=$(cd "$project" && pwd -P)
[ -f "$project/ProjectSettings/ProjectVersion.txt" ] || echo 'm_EditorVersion: 6000.0.71f1' > "$project/ProjectSettings/ProjectVersion.txt"
[ -f "$project/Packages/manifest.json" ] || printf '{"dependencies":{"com.unity.modules.imgui":"1.0.0","com.unity.modules.jsonserialize":"1.0.0"}}\n' > "$project/Packages/manifest.json"
cp editors/unity/Tests~/Player/BuildBench.cs "$project/Assets/Editor/"
cp editors/unity/Tests~/Player/ShaderBench.cs editors/unity/Runtime/FledgeMetal.cs "$project/Assets/"
cp editors/shaders/scale.fdg "$project/Assets/Resources/scale.txt"
cp "$d/metal/libFledgeMetal.dylib" "$project/Assets/Plugins/"
python3 editors/unity/Tests~/Player/standard.py "$d/release/fledge" "$project/Assets/Resources/StandardFledge.shader"
if [ -n "${EFFECTS:-}" ]; then
for item in Gamma Sharp Color; do
    for side in Unity Fledge; do
        cp "$EFFECTS/$item$side.shader" "$project/Assets/Resources/"
    done
done
fi
"$UNITY_EDITOR" -batchmode -quit -projectPath "$project" -executeMethod BuildBench.Build -logFile "$project/build.log" || {
    grep -iE 'error|exception|shader warning' "$project/build.log" | tail -22
    exit 1
}
grep PLAYER_BUILD_OK "$project/build.log"
