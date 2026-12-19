#!/bin/bash
# Prints the folder of Windows.Win32.winmd and Microsoft.Direct3D.D3D12.winmd (github.com/microsoft/win32metadata;
# Direct3D 12 has its own file since version 63), downloading them once from NuGet:
# Microsoft.Windows.SDK.Win32Metadata, pinned below with SHA-256 sums. The package is 6.7 MB, the files 24 MB.
# Kept in $FLEDGE_WINMD_DIR (default ~/.cache/fledge-winmd/VERSION). Needs curl and unzip (or python3).
set -e
V=71.0.52-preview
SHA=080784d85f754015806565f7502c00d7b7ad55c2965e008b42475995e7ee6994
SHA12=bca2f7053543c734ca5df9c4242c1508f5d1173fbe502f4fcc1f03e6de095176
DIR=${FLEDGE_WINMD_DIR:-$HOME/.cache/fledge-winmd/$V}
F=$DIR/Windows.Win32.winmd
F12=$DIR/Microsoft.Direct3D.D3D12.winmd
sum() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
if [ ! -f "$F" ] || [ ! -f "$F12" ] || [ "$(sum "$F")" != "$SHA" ] || [ "$(sum "$F12")" != "$SHA12" ]; then
	mkdir -p "$DIR"
	PKG=$DIR/pkg.zip
	curl -sSfL -o "$PKG" "https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.win32metadata/$V/microsoft.windows.sdk.win32metadata.$V.nupkg"
	if command -v unzip >/dev/null; then
		unzip -o -q "$PKG" Windows.Win32.winmd Microsoft.Direct3D.D3D12.winmd -d "$DIR"
	else
		python3 -c "import sys, zipfile; [zipfile.ZipFile(sys.argv[1]).extract(n, sys.argv[2]) for n in ('Windows.Win32.winmd', 'Microsoft.Direct3D.D3D12.winmd')]" "$PKG" "$DIR"
	fi
	rm -f "$PKG"
	if [ "$(sum "$F")" != "$SHA" ] || [ "$(sum "$F12")" != "$SHA12" ]; then
		echo "win32metadata: wrong SHA-256" >&2
		rm -f "$F" "$F12"
		exit 1
	fi
fi
echo "$DIR"
