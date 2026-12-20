#!/bin/bash
# Installs an archive of tools/dist.sh on the oldest Linux that README.md promises, glibc 2.34 with its own GCC 11, and
# runs a hello-world project there (tools/install_check.sh). Needs docker.
# With the archive of `tools/dist.sh --embed` too: builds its example there (tools/embed_check.sh).
# Usage: tools/oldest_linux.sh ARCHIVE [EMBED_ARCHIVE]   (paths inside the repository)
set -euo pipefail
cd "$(dirname "$0")/.."
docker run --rm -v "$PWD:/w:ro" -w /w almalinux:9 bash -euc '
    ldd --version | grep "2\.34"
    dnf install -y -q gcc tar gzip diffutils python3 > /dev/null
    gcc --version | grep "^gcc.* 11\."
    bash tools/install_check.sh "$0"
    [ -z "$1" ] || bash tools/embed_check.sh "$1"' "$1" "${2:-}"
