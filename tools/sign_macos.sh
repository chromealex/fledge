#!/bin/bash
# Signs and notarizes the macOS release archives of tools/dist.sh (fledge-aarch64-apple-darwin.tar.gz,
# fledge-x86_64-apple-darwin.tar.gz) in place, then writes their .sha256 again and SHA256SUMS of their folder.
#
# Usage: tools/sign_macos.sh [--dry-run] [--no-notarize] [--identity ID] ARCHIVE...
#   --dry-run      print every command, change nothing (no unpacking, signing or submitting)
#   --no-notarize  sign and verify only
#   --identity ID  a codesign identity (its SHA-1 or full name); `-` signs ad hoc, for testing the flags
#                  (no timestamp, no notarization). Default: the "Developer ID Application" identity of team
#                  $FLEDGE_SIGN_TEAM (2CGDESX4ZX), found with `security find-identity -v -p codesigning`.
# Environment: FLEDGE_NOTARY_PROFILE  keychain profile of notarytool (default fledge-notary), made once with
#                xcrun notarytool store-credentials fledge-notary --apple-id APPLE_ID --team-id 2CGDESX4ZX
#              FLEDGE_SIGN_TEAM       team ID (default 2CGDESX4ZX)
#
# Per archive: unpack, `codesign --force --options runtime --timestamp` fledge and fledge-interp with tools/fledge.entitlements:
# allow-jit and allow-unsigned-executable-memory, as `fledge run` and `test` compile to memory (Cranelift; under the
# hardened runtime without them the kernel kills fledge, exit 137); disable-library-validation, as `run` loads
# Homebrew libraries (libcurl, OpenSSL, SDL2), `link` libraries and `run --hot` libraries not signed by this team.
# Then verify (`codesign --verify --strict`, hardened runtime and team
# in `codesign -d`, `fledge --version` and a hello world under the hardened runtime when this Mac can run it), zip it
# and `xcrun notarytool submit --wait`, then pack the same signed binary into the tar.gz again. The unsigned
# originals move to unsigned/ next to the archives. A bare binary in a tar.gz cannot be stapled (only apps, pkg and
# dmg can): Gatekeeper looks the notarization ticket up online the first time the binary runs. Files that curl,
# install.sh and Homebrew download carry no quarantine flag, so Gatekeeper does not check them at all; a download
# from a browser is checked, and passes once notarized. No key or password is read or printed by this script.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dry= notarize=1 identity=
team=${FLEDGE_SIGN_TEAM:-2CGDESX4ZX}
profile=${FLEDGE_NOTARY_PROFILE:-fledge-notary}
ent=$root/tools/fledge.entitlements
archives=()
while [ $# -gt 0 ]; do
    case $1 in
        --dry-run) dry=1 ;;
        --no-notarize) notarize= ;;
        --identity) identity=$2; shift ;;
        -h | --help) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
        -*) echo "sign_macos: unknown option $1" >&2; exit 2 ;;
        *) archives+=("$1") ;;
    esac
    shift
done
[ ${#archives[@]} -gt 0 ] || { echo "usage: tools/sign_macos.sh [--dry-run] [--no-notarize] [--identity ID] ARCHIVE..." >&2; exit 2; }
[ "$(uname -s)" = Darwin ] || { echo "sign_macos: needs macOS (codesign, notarytool)" >&2; exit 2; }

# the command, quoted, then (unless --dry-run) run it
run() {
    printf '+'; printf ' %q' "$@"; printf '\n'
    [ -n "$dry" ] || "$@"
}
sha256() { shasum -a 256 "$1" | awk '{print $1}'; }

# the identity: by team ID, never a guess between several
if [ -z "$identity" ]; then
    found=$(security find-identity -v -p codesigning | grep "\"Developer ID Application: .* ($team)\"" || true)
    if [ "$(printf '%s' "$found" | grep -c .)" != 1 ]; then
        echo "sign_macos: need exactly one valid \"Developer ID Application: ... ($team)\" identity in the keychain, found:" >&2
        security find-identity -v -p codesigning | grep -o '"[^"]*"' >&2 || true
        [ -n "$dry" ] || exit 1
        identity="Developer ID Application: ? ($team)"
    else
        identity=$(printf '%s' "$found" | awk '{print $2}')   # SHA-1 of the certificate: names can repeat
        echo "identity: $(printf '%s' "$found" | grep -o '"[^"]*"') ($identity)"
    fi
fi
adhoc=; [ "$identity" = - ] && adhoc=1
if [ -n "$adhoc" ] && [ -n "$notarize" ]; then
    echo "sign_macos: an ad-hoc signature cannot be notarized; notarization skipped"
    notarize=
fi
if [ -n "$notarize" ] && [ -z "$dry" ]; then
    xcrun notarytool history --keychain-profile "$profile" >/dev/null 2>&1 || {
        echo "sign_macos: no notarytool keychain profile \"$profile\". Make it once (it asks for an app-specific password):" >&2
        echo "  xcrun notarytool store-credentials $profile --apple-id YOUR_APPLE_ID --team-id $team" >&2
        exit 1
    }
fi
ts=(--timestamp); [ -n "$adhoc" ] && ts=()

tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
dirs=()
for a in "${archives[@]}"; do
    [ -f "$a" ] || [ -n "$dry" ] || { echo "sign_macos: no archive $a" >&2; exit 1; }
    file=$(basename "$a")
    case $file in
        fledge-embed-*) echo "== $file: a static library, nothing to sign: who links it signs the program"
            dirs+=("$(cd "$(dirname "$a")" && pwd)"); continue ;;
        fledge-*-apple-darwin.tar.gz) ;;
        *) echo "sign_macos: $file is not a macOS archive of tools/dist.sh (fledge-TARGET-apple-darwin.tar.gz)" >&2; exit 1 ;;
    esac
    dir=$(cd "$(dirname "$a")" && pwd)
    name=${file%.tar.gz}
    work=$tmp/$name
    bin=$work/$name/fledge
    echo "== $file"
    run mkdir -p "$work"
    run tar -xzf "$dir/$file" -C "$work"
    [ -n "$dry" ] || file "$bin" | grep -q Mach-O || { echo "sign_macos: $bin is not a Mach-O binary" >&2; exit 1; }

    for b in "$bin" "$bin-interp"; do
        run bash "$root/tools/macos_min.sh" "$b"
        run codesign --force --options runtime ${ts[@]+"${ts[@]}"} --entitlements "$ent" --sign "$identity" "$b"
        run codesign --verify --strict --verbose=2 "$b"
    done
    if [ -z "$dry" ]; then
        info=$(codesign -d --verbose=4 "$bin" 2>&1)
        echo "$info" | grep -E '^(Authority|TeamIdentifier|Timestamp|CodeDirectory)' || true
        echo "$info" | grep -q 'flags=.*runtime' || { echo "sign_macos: no hardened runtime in the signature" >&2; exit 1; }
        [ -n "$adhoc" ] || echo "$info" | grep -q "^TeamIdentifier=$team" || { echo "sign_macos: signed by another team" >&2; exit 1; }
        [ -n "$adhoc" ] || echo "$info" | grep -q '^Timestamp=' || { echo "sign_macos: no secure timestamp" >&2; exit 1; }
        # the signed binary works under the hardened runtime: JIT (run) and the C build when this Mac can run it
        if arch -"$(lipo -archs "$bin" | awk '{print $1}')" /usr/bin/true 2>/dev/null; then
            { "$bin" --version 2>&1 || true; } | head -1
            printf 'fn main() {\n\tprint("signed ok")\n}\n' > "$tmp/hello.fdg"
            [ "$("$bin" run "$tmp/hello.fdg")" = "signed ok" ] || { echo "sign_macos: fledge run fails when signed" >&2; exit 1; }
            [ "$("$bin" run --interpret "$tmp/hello.fdg")" = "signed ok" ] || { echo "sign_macos: fledge run --interpret fails when signed" >&2; exit 1; }
        else
            echo "(this Mac cannot run $(lipo -archs "$bin"); signature checked only)"
        fi
    fi

    if [ -n "$notarize" ]; then
        zip=$tmp/$name.zip   # notarytool takes zip, pkg or dmg, not tar.gz
        run ditto -c -k --keepParent "$work/$name" "$zip"
        printf '+ xcrun notarytool submit %q --keychain-profile %q --wait --output-format json\n' "$zip" "$profile"
        if [ -z "$dry" ]; then
            out=$(xcrun notarytool submit "$zip" --keychain-profile "$profile" --wait --output-format json)
            echo "$out"
            status=$(printf '%s' "$out" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("status",""))')
            if [ "$status" != Accepted ]; then
                id=$(printf '%s' "$out" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("id",""))')
                [ -z "$id" ] || xcrun notarytool log "$id" --keychain-profile "$profile" >&2 || true
                echo "sign_macos: notarization of $file: ${status:-failed}" >&2
                exit 1
            fi
            # spctl -a -t install applies to pkg and dmg only; for a command-line binary this asks Apple for the
            # ticket (needs the network); informational, as spctl calls a bare binary "not an app"
            codesign --verify --check-notarization -R=notarized --verbose "$bin" 2>&1 || echo "(notarization check online failed; the submission was Accepted)"
        fi
    fi

    run mkdir -p "$dir/unsigned"
    if [ -e "$dir/unsigned/$file" ]; then   # signed again: keep the first, unsigned original
        run rm "$dir/$file"
    else
        run mv "$dir/$file" "$dir/unsigned/$file"
    fi
    # the same layout as tools/dist.sh: no extended attributes or ._ files
    printf '+ (cd %q && COPYFILE_DISABLE=1 tar -czf %q %q)\n' "$work" "$dir/$file" "$name"
    [ -n "$dry" ] || (cd "$work" && COPYFILE_DISABLE=1 tar -czf "$dir/$file" "$name")
    printf '+ echo "<sha256>  %s" > %q\n' "$file" "$dir/$file.sha256"
    [ -n "$dry" ] || echo "$(sha256 "$dir/$file")  $file" > "$dir/$file.sha256"
    case " ${dirs[*]-} " in *" $dir "*) ;; *) dirs+=("$dir") ;; esac
done

# SHA256SUMS as release.yml makes it: every .sha256 of the folder
for d in "${dirs[@]}"; do
    printf '+ (cd %q && cat *.sha256 > SHA256SUMS)\n' "$d"
    [ -n "$dry" ] || { (cd "$d" && cat ./*.sha256 > SHA256SUMS); cat "$d/SHA256SUMS"; }
done
echo
echo "Next, into the draft release (not published):"
for d in "${dirs[@]}"; do
    echo "  gh release upload vVERSION $(cd "$d" && ls -1 fledge-*-apple-darwin.tar.gz fledge-*-apple-darwin.tar.gz.sha256 2>/dev/null | sed "s|^|$d/|" | tr '\n' ' ')$d/SHA256SUMS --clobber"
done
