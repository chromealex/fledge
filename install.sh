#!/bin/sh
# Installs Fledge from GitHub releases:
#   curl -fsSL https://raw.githubusercontent.com/chromealex/fledge/main/install.sh | sh
#   curl -fsSL .../install.sh | sh -s -- --prefix /usr/local --version 1.0.0
# Options (or environment):
#   --prefix DIR     FLEDGE_INSTALL   where to install; the binary goes to DIR/bin (default ~/.fledge), and
#                                     fledge-interp, which `fledge run --interpret` starts by itself, to DIR/libexec
#   --version V      FLEDGE_VERSION   a release such as 1.0.0 (default: the latest)
#   --archive A      FLEDGE_INSTALL_ARCHIVE  a local file or URL of an archive instead of the release (for tests);
#                    its checksum is A.sha256 next to it, or FLEDGE_INSTALL_SHA256
#                    FLEDGE_REPO      owner/name on GitHub (default chromealex/fledge)
# Windows: use install.ps1.
set -eu

repo=${FLEDGE_REPO:-chromealex/fledge}
prefix=${FLEDGE_INSTALL:-$HOME/.fledge}
version=${FLEDGE_VERSION:-latest}
archive=${FLEDGE_INSTALL_ARCHIVE:-}
while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) prefix=$2; shift 2 ;;
        --prefix=*) prefix=${1#*=}; shift ;;
        --version) version=$2; shift 2 ;;
        --version=*) version=${1#*=}; shift ;;
        --archive) archive=$2; shift 2 ;;
        --archive=*) archive=${1#*=}; shift ;;
        -h | --help) sed -n '2,14p' "$0" 2>/dev/null || true; exit 0 ;;
        *) echo "install.sh: unknown option $1" >&2; exit 2 ;;
    esac
done

say() { printf '%s\n' "$*"; }
die() { printf 'install.sh: %s\n' "$*" >&2; exit 1; }

case "$(uname -s)" in
    Darwin) os=apple-darwin ;;
    Linux) os=unknown-linux-gnu ;;
    MINGW* | MSYS* | CYGWIN*) die "on Windows run install.ps1 in PowerShell: irm https://raw.githubusercontent.com/$repo/main/install.ps1 | iex" ;;
    *) die "no release for $(uname -s); build from source: https://github.com/$repo" ;;
esac
case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    arm64 | aarch64) arch=aarch64 ;;
    *) die "no release for $(uname -m); build from source: https://github.com/$repo" ;;
esac
# a shell under Rosetta says x86_64 on an Apple processor: take the native build
if [ "$os" = apple-darwin ] && [ "$arch" = x86_64 ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ]; then
    arch=aarch64
fi
target=$arch-$os
name=fledge-$target

if command -v curl >/dev/null 2>&1; then
    fetch() { curl -fsSL --retry 3 -o "$2" "$1"; }
elif command -v wget >/dev/null 2>&1; then
    fetch() { wget -q -O "$2" "$1"; }
else
    die "needs curl or wget"
fi
if command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
    sha256() { shasum -a 256 "$1" | awk '{print $1}'; }
else
    die "needs sha256sum or shasum to check the download"
fi

tmp=$(mktemp -d 2>/dev/null || mktemp -d -t fledge)
trap 'rm -rf "$tmp"' EXIT INT TERM

if [ -n "$archive" ]; then
    src=$archive
else
    case "$version" in
        latest) src=https://github.com/$repo/releases/latest/download/$name.tar.gz ;;
        v*) src=https://github.com/$repo/releases/download/$version/$name.tar.gz ;;
        *) src=https://github.com/$repo/releases/download/v$version/$name.tar.gz ;;
    esac
fi
say "Fledge: $target from $src"
case "$src" in
    http://* | https://* | file://*)
        fetch "$src" "$tmp/fledge.tar.gz" || die "cannot download $src"
        if [ -n "${FLEDGE_INSTALL_SHA256:-}" ]; then
            want=$FLEDGE_INSTALL_SHA256
        else
            fetch "$src.sha256" "$tmp/sum" || die "cannot download $src.sha256"
            want=$(awk '{print $1}' "$tmp/sum")
        fi
        ;;
    *)
        [ -f "$src" ] || die "no file $src"
        cp "$src" "$tmp/fledge.tar.gz"
        if [ -n "${FLEDGE_INSTALL_SHA256:-}" ]; then
            want=$FLEDGE_INSTALL_SHA256
        else
            [ -f "$src.sha256" ] || die "no checksum $src.sha256 (or set FLEDGE_INSTALL_SHA256)"
            want=$(awk '{print $1}' "$src.sha256")
        fi
        ;;
esac
got=$(sha256 "$tmp/fledge.tar.gz")
[ "$got" = "$want" ] || die "checksum mismatch: expected $want, got $got"

mkdir "$tmp/x"
tar -xzf "$tmp/fledge.tar.gz" -C "$tmp/x" || die "cannot unpack the archive"
dir=$(find "$tmp/x" -mindepth 1 -maxdepth 1 -type d | head -n 1)
[ -n "$dir" ] && [ -f "$dir/fledge" ] || die "the archive has no fledge binary"
mkdir -p "$prefix/bin" "$prefix/share/doc/fledge" || die "cannot create $prefix (try --prefix)"
# replace by rename, so a running fledge keeps its file
put() {
    cp "$1" "$2/.$3.new"
    chmod 755 "$2/.$3.new"
    mv -f "$2/.$3.new" "$2/$3"
}
put "$dir/fledge" "$prefix/bin" fledge
# older archives have no fledge-interp; fledge works without it
if [ -f "$dir/fledge-interp" ]; then
    mkdir -p "$prefix/libexec" || die "cannot create $prefix/libexec"
    put "$dir/fledge-interp" "$prefix/libexec" fledge-interp
fi
for f in LICENSE THIRD-PARTY-NOTICES README.md CHANGELOG.md; do
    [ -f "$dir/$f" ] && cp "$dir/$f" "$prefix/share/doc/fledge/"
done
say "Installed $("$prefix/bin/fledge" --version) to $prefix/bin/fledge"

if ! command -v cc >/dev/null 2>&1 && ! command -v clang >/dev/null 2>&1 && ! command -v gcc >/dev/null 2>&1; then
    say "Note: fledge build needs a C compiler (clang or gcc): xcode-select --install on macOS, apt install clang on Debian/Ubuntu."
fi
case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *)
        case "${SHELL:-}" in
            */zsh) rc=~/.zshrc ;;
            */bash) rc=~/.bashrc ;;
            */fish) rc= ;;
            *) rc=~/.profile ;;
        esac
        say ""
        say "Add Fledge to your PATH:"
        if [ -z "$rc" ]; then
            say "  fish_add_path $prefix/bin"
        else
            say "  echo 'export PATH=\"$prefix/bin:\$PATH\"' >> $rc && export PATH=\"$prefix/bin:\$PATH\""
        fi
        ;;
esac
