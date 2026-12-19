#!/bin/bash
# in.sh COMMAND...: runs a command in the x86-64 folder, with the two shared folders and a clean environment.
set -euo pipefail
x=/x86
mkdir -p $x/{proc,sys,dev,dl,exchange,work,root}
mountpoint -q $x/proc || mount -t proc proc $x/proc
mountpoint -q $x/sys || mount --rbind --make-rslave /sys $x/sys
mountpoint -q $x/dev || mount --rbind --make-rslave /dev $x/dev
mountpoint -q $x/dl || mount --bind /dl $x/dl
mountpoint -q $x/exchange || mount --bind /exchange $x/exchange
cp -L /etc/resolv.conf $x/etc/resolv.conf
exec env -i HOME=/root LC_ALL=C.UTF-8 TERM=dumb PATH=/opt/rust/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin chroot $x "$@"
