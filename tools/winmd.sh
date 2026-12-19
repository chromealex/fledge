#!/bin/bash
# Prints the path of Windows.Win32.winmd, the metadata that `fledge bind` reads, downloading it once: it is the copy
# in Microsoft's crate windows-bindgen (github.com/microsoft/windows-rs), MIT or Apache-2.0, made from win32metadata
# 63.0.31. The NuGet package of win32metadata itself is under the Windows SDK licence terms, so it is not used.
# Usage: tools/winmd.sh [windows-bindgen-VERSION.crate]   a crate file you have already, instead of the download
# FLEDGE_WINMD=FILE.winmd: prints that path and does nothing else.
# Kept in $FLEDGE_WINMD_DIR (default ~/.cache/fledge-winmd/windows-bindgen-VERSION) with the licence files.
# The crate is 9 MB, the .winmd 24 MB; both are checked by SHA-256. Needs curl and tar.
set -e
if [ -n "$FLEDGE_WINMD" ]; then echo "$FLEDGE_WINMD"; exit; fi
V=0.66.0
NAME=windows-bindgen-$V
CRATE_SHA=81b7ec123a4eadd44d1f44f76804316b477b2537abed9a2ab950b3c54afa1fcf
SHA=97d24cf1a9dc3e50782bbf1dba0952bf6a025fa583d8b3ae6c5ef713b463c869
DIR=${FLEDGE_WINMD_DIR:-$HOME/.cache/fledge-winmd/$NAME}
F=$DIR/Windows.Win32.winmd
sum() { if command -v sha256sum >/dev/null; then sha256sum < "$1"; else shasum -a 256 < "$1"; fi | cut -d' ' -f1; }
check() { [ "$(sum "$1")" = "$2" ] || { echo "$1: wrong SHA-256" >&2; exit 1; }; }
if [ ! -f "$F" ] || [ "$(sum "$F")" != "$SHA" ]; then
	mkdir -p "$DIR"
	TMP=$(mktemp -d "$DIR/tmp.XXXXXX")
	trap 'rm -rf "$TMP"' EXIT
	CRATE=$1
	if [ -z "$CRATE" ]; then
		CRATE=$TMP/$NAME.crate
		curl -sSfL --retry 3 -o "$CRATE" "https://static.crates.io/crates/windows-bindgen/$NAME.crate"
	fi
	check "$CRATE" $CRATE_SHA
	tar -xzf - -C "$TMP" "$NAME/default/Windows.Win32.winmd" "$NAME/license-mit" "$NAME/license-apache-2.0" < "$CRATE"
	check "$TMP/$NAME/default/Windows.Win32.winmd" $SHA
	mv -f "$TMP/$NAME/license-mit" "$TMP/$NAME/license-apache-2.0" "$DIR/"
	mv -f "$TMP/$NAME/default/Windows.Win32.winmd" "$F"
fi
echo "$F"
