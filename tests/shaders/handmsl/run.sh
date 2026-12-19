#!/bin/bash
# Fledge shaders and hand-written MSL in one pipeline and on one buffer: tests/shaders.sh runs it where there is Metal.
# Usage: run.sh FLEDGE METALRUN DIR
set -e
here=$(cd "$(dirname "$0")" && pwd)
f=$3/lights.metal
"$1" shader "$here/lights.fdg" --target msl -o "$f" >/dev/null
python3 -c "import sys; open(sys.argv[1],'wb').write(bytes(128)); open(sys.argv[2],'wb').write(bytes(16))" "$3/lights.bin" "$3/total.bin"
"$2" "$f" compute fill 4 1 1 "buf:$3/lights.bin"
mv "$3/lights.bin.out" "$3/lights.bin"
"$2" "$here/hand.metal" compute total 4 1 1 "buf:$3/lights.bin" "buf:$3/total.bin"
"$2" "$here/hand.metal" render "vs@$f" fs 2 2 "$3/handmsl.out" "buf:$3/lights.bin"
python3 - "$3" <<'PY'
import struct, sys
def floats(name):
    d = open(f"{sys.argv[1]}/{name}", "rb").read()
    return list(struct.unpack(f"<{len(d) // 4}f", d))
want = [3 * x + 0.75 + 20 * x + 100 * x + 1000 * (x % 2) for x in range(4)]
assert floats("total.bin.out") == want, (floats("total.bin.out"), want)
pixels = [v for y in (0.25, 0.75) for x in (0.25, 0.75) for v in (x, y, 1.0, 1.0)]
got = floats("handmsl.out")
assert all(abs(a - b) < 1e-5 for a, b in zip(got, pixels)) and len(got) == 16, (got, pixels)
PY
echo "handmsl: Fledge and hand-written MSL agree"
