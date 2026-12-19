#!/bin/bash
# Root in the arm64 guest: makes /x86, an Ubuntu 24.04 for x86-64 whose programs Rosetta runs, with the pinned tools.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
x=/x86
grep -q enabled /proc/sys/fs/binfmt_misc/rosetta || { echo "Rosetta isn't registered in this guest" >&2; exit 1; }
# F: the kernel opened Rosetta already, so it also works inside another root folder
grep -q '^flags:.*F' /proc/sys/fs/binfmt_misc/rosetta || { echo "Rosetta is registered without F" >&2; exit 1; }

[ -e /swapfile ] || { fallocate -l 8G /swapfile && chmod 600 /swapfile && mkswap -q /swapfile; }
swapon --show | grep -q /swapfile || swapon /swapfile

if [ ! -e $x/.made ]; then
	apt-get update -q && apt-get install -qy debootstrap
	if [ ! -e $x/.unpacked ]; then
		rm -rf $x
		debootstrap --arch=amd64 --foreign --variant=minbase --components=main,universe \
			--include=ca-certificates,curl,diffutils,file,findutils,gawk,gcc,git,libc6-dev,make,patch,procps,python3,unzip,xz-utils,zip \
			noble $x http://archive.ubuntu.com/ubuntu
		touch $x/.unpacked
	fi
	mkdir -p $x/{proc,sys,dev}
	mountpoint -q $x/proc || mount -t proc proc $x/proc
	[ ! -e $x/debootstrap/debootstrap ] || chroot $x /debootstrap/debootstrap --second-stage
	touch $x/.made
fi

# Rust nightly 2026-08-15, the one that antt/rust-toolchain.toml names; Bazel 9.3.1 (.bazelversion)
if [ ! -e $x/opt/rust/.made ]; then
	mkdir -p $x/opt/rust $x/tmp/rust
	for part in rustc cargo rust-std; do tar xzf /dl/$part-nightly-x86_64-unknown-linux-gnu.tar.gz -C $x/tmp/rust; done
	tar xzf /dl/rust-std-nightly-x86_64-unknown-linux-musl.tar.gz -C $x/tmp/rust
	for folder in $x/tmp/rust/*/; do
		bash /exchange/guest/in.sh bash "/tmp/rust/$(basename "$folder")/install.sh" --prefix=/opt/rust --disable-ldconfig
	done
	rm -rf $x/tmp/rust; touch $x/opt/rust/.made
fi
install -m 755 /dl/bazel-9.3.1-linux-x86_64 $x/usr/local/bin/bazel
if [ ! -e $x/work/rattle/README.md ]; then mkdir -p $x/work && tar xf /exchange/rattle.tar -C $x/work; fi
bash /exchange/guest/in.sh bash -c 'uname -m; gcc --version | head -1; rustc --version; cargo --version; bazel --version; nproc; free -g | sed -n 2p'
