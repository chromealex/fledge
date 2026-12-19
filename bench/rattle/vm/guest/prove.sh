#!/bin/bash
# The proved build, with Bazel: each program of /exchange/programs as a crate of its own module, as tests/outside of
# Rattle does it. `bazel build` checks the proofs of the library first, then each program's (safety only: the Rust
# dialect has no contracts). Bazel fetches its rules and Rust from the addresses pinned in MODULE.bazel.lock; the
# Rust archives come from /dl.
set -uo pipefail
work=/work/proved
rm -rf $work; mkdir -p $work; cd $work
echo 9.3.1 > .bazelversion
cat /work/rattle/rattle/.bazelrc > .bazelrc
cat > MODULE.bazel <<'M'
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "../rattle/rattle")
M
python3 -I - <<'P'
import json, os
for p in json.load(open("/exchange/programs/pack.json"))["programs"]:
    os.makedirs(p["name"] + "/src")
    open(p["name"] + "/src/main.rs", "w").write(p["source"])
    open(p["name"] + "/BUILD.bazel", "w").write(p["build_file"])
P
log=/exchange/log/prove.log; : > $log
for crate in */; do
	crate=${crate%/}
	if bazel --output_user_root=/work/bazel build --distdir=/dl "//$crate" >> $log 2>&1; then
		./bazel-bin/$crate/$crate > out.txt; echo "$crate: proved safe, exit $?, $(sha256sum < out.txt | cut -c1-16)"
	else echo "$crate: NOT proved (see log/prove.log)"; fi
done | tee /exchange/programs/proved.txt
