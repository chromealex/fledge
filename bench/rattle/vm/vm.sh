#!/bin/bash
# Builds Rattle (github.com/anthropics/rattle, Apache-2.0) in a Linux VM on this Mac, then compiles and runs our
# programs with it. Nothing here downloads to the host: the archives are fetched and checked beforehand into $DL.
#
#   vm.sh create       install Lima from $DL, make and start the VM
#   vm.sh setup        in the VM: an x86-64 Ubuntu 24.04 folder, gcc, Rust, Bazel (about 10 minutes)
#   vm.sh probe        in the VM: do x86-64 programs with AVX2 run? Run it before the long build
#   vm.sh bootstrap    in the VM, in the background: build the compiler up to stage 2 (hours); goes on where it stopped
#   vm.sh bootstrap 5  the same up to stage 5, which the authors' bootstrap.sh does
#   vm.sh status       how far it is
#   vm.sh programs     send our programs, compile and run them, and bring the results back (bench/rattle/results.json)
#   vm.sh prove        build the programs with Bazel, which also proves them safe (the library's proofs come first)
#   vm.sh stop|start|shell
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
DL=/Volumes/KINGSTON/fledge-build/rattle/dl
SOURCE=/Volumes/RATTLE/rattle
COMMIT=3237c1496bb7566637d2bacf51c67d8c984d4e56
TOP=/Volumes/RATTLE
EXCHANGE=$TOP/exchange
export LIMA_HOME=$TOP/lima
limactl=$TOP/lima-2.3.1/bin/limactl
name=rattle

sha() { # sha SUM FILE
	echo "$1  $DL/$2" | shasum -a 256 -c - >/dev/null || { echo "$2 has the wrong checksum" >&2; exit 1; }
}
check_downloads() {
	sha "$(awk '$2 ~ /^\*?lima-2.3.1-Darwin-arm64.tar.gz$/ { print $1 }' $DL/lima-SHA256SUMS)" lima-2.3.1-Darwin-arm64.tar.gz
	sha ea34206e23c020547e9545654f3ac9369bfd6e02b5d29e0686b143a14cbe73a7 ubuntu-24.04-server-cloudimg-arm64.img
	local f
	for f in "$DL"/*.tar.gz.sha256 "$DL"/bazel-*.sha256; do sha "$(awk '{ print $1 }' "$f")" "$(basename "$f" .sha256)"; done
}
room() { # at least 15 GB on KINGSTON, which holds the image of $TOP too
	local free; free=$(df -k /Volumes/KINGSTON | awk 'NR == 2 { print int($4 / 1048576) }')
	[ "$free" -ge 15 ] || { echo "only $free GB free on KINGSTON" >&2; exit 3; }
}
send_scripts() {
	mkdir -p "$EXCHANGE/guest" "$EXCHANGE/log"
	cp "$here"/guest/* "$here/probe.rs" "$EXCHANGE/guest/"
}
root() { "$limactl" shell --workdir / $name sudo "$@"; }

case ${1:-} in
create)
	room; check_downloads; send_scripts
	[ -x "$limactl" ] || { mkdir -p $TOP/lima-2.3.1 && tar xzf $DL/lima-2.3.1-Darwin-arm64.tar.gz -C $TOP/lima-2.3.1; }
	[ "$(git -C $SOURCE rev-parse HEAD)" = $COMMIT ] || { echo "$SOURCE is not at $COMMIT" >&2; exit 1; }
	[ -e $EXCHANGE/rattle.tar ] || { git -C $SOURCE archive --prefix=rattle/ -o $EXCHANGE/rattle.tar.new $COMMIT && mv $EXCHANGE/rattle.tar{.new,}; }
	"$limactl" create --tty=false --name=$name "$here/lima.yaml"
	"$limactl" start --tty=false $name ;;
setup) send_scripts; root bash /exchange/guest/setup.sh ;;
probe) send_scripts; root bash /exchange/guest/in.sh bash /exchange/guest/probe.sh ;;
bootstrap)
	room; send_scripts
	# a unit of systemd, so a lost connection does not end it
	root systemd-run --unit=rattle-bootstrap --collect \
		--property=StandardOutput=append:/exchange/log/bootstrap.log --property=StandardError=append:/exchange/log/bootstrap.log \
		bash /exchange/guest/in.sh bash /exchange/guest/bootstrap.sh "${2:-2}"
	echo "started; vm.sh status shows it, and $EXCHANGE/log/bootstrap.log" ;;
status)
	root systemctl is-active rattle-bootstrap || true
	root bash /exchange/guest/in.sh bash -c 'cd /work/rattle/rattle && ls -l --time-style=+%H:%M build/done 2>/dev/null; ls build/stage1/bootstrap.work/src 2>/dev/null | wc -l; df -h / | tail -1; free -g | head -2'
	tail -n 15 $EXCHANGE/log/bootstrap.log 2>/dev/null || true ;;
programs)
	send_scripts
	python3 "$here/../bench.py" pack "$EXCHANGE/programs"
	rm -f "$EXCHANGE/programs/results.json"
	root bash /exchange/guest/in.sh python3 -I /exchange/guest/programs.py
	cp "$EXCHANGE/programs/results.json" "$here/../results.json"
	python3 "$here/../bench.py" report ;;
prove) send_scripts; root bash /exchange/guest/in.sh bash /exchange/guest/prove.sh ;;
start|stop) "$limactl" "$1" $name ;;
shell) "$limactl" shell --workdir / $name ;;
*) sed -n '2,16p' "$0"; exit 2 ;;
esac
