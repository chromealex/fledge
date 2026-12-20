#!/bin/bash
# Run in a fresh Unity project. No changes to the caller's Assets or Packages.
set -eu
: "${UNITY_EDITOR:?Set UNITY_EDITOR to the Unity 6 executable}"
: "${FLEDGE_BIN:?Set FLEDGE_BIN to the Fledge executable}"
here=$(cd "$(dirname "$0")" && pwd)
d=$(mktemp -d "${TMPDIR:-/tmp}/fledge-unity.XXXXXXXX")
mkdir -p "$d/Assets/Editor" "$d/Assets/Test Folder" "$d/Packages/dev.fledge.shaders" "$d/ProjectSettings"
printf '{"dependencies": {}}\n' > "$d/Packages/manifest.json"
cp -R "$here/../Editor" "$here/../package.json" "$d/Packages/dev.fledge.shaders/"
cp "$here/FledgeSmoke.cs" "$d/Assets/Editor/"
cp "$here/../../shaders/scale.fdg" "$d/Assets/Test Folder/"
echo "Test project at $d"
"$UNITY_EDITOR" -batchmode -quit -projectPath "$d" -executeMethod FledgeSmoke.Run -logFile "$d/Editor.log" || { tail -45 "$d/Editor.log"; exit 1; }
grep FLEDGE_IMPORT_OK "$d/Editor.log"
grep -E 'FLEDGE_GPU_(OK|SKIPPED)' "$d/Editor.log"
