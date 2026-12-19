<?php
// pipe: forked producer -> THREADS forked workers -> collector (the parent). Each worker has a Unix stream socket pair
// from the producer (which deals values round-robin) and one to the collector (which waits with socket_select); every
// buffer is set to 4096 bytes, i.e. about 1024 values of 4 bytes, so a full buffer blocks the writer like a bounded queue.

const END = 0xFFFFFFFF;

function mix(int $x): int
{
    $h = $x;
    for ($i = 0; $i < 100; $i++) $h = ($h * 1664525 + 1013904223) & 0xFFFFFFFF;
    return $h;
}

function pair(): array
{
    socket_create_pair(AF_UNIX, SOCK_STREAM, 0, $p);
    foreach ($p as $s) {
        socket_set_option($s, SOL_SOCKET, SO_SNDBUF, 4096);
        socket_set_option($s, SOL_SOCKET, SO_RCVBUF, 4096);
    }
    return $p; // write to [0], read from [1]
}

ini_set("memory_limit", "-1");
$n = (int)($argv[1] ?? 200000);
$threads = (int)(getenv("THREADS") ?: 28);
$in = $out = $pids = [];
for ($t = 0; $t < $threads; $t++) {
    $in[] = pair();
    $out[] = pair();
}
for ($t = 0; $t < $threads; $t++) { // the workers
    if (($pids[] = pcntl_fork()) === 0) {
        while (socket_recv($in[$t][1], $buf, 4, MSG_WAITALL) == 4 && ($x = unpack("N", $buf)[1]) != END)
            socket_write($out[$t][0], pack("N", mix($x)));
        exit(0);
    }
}
if (($pids[] = pcntl_fork()) === 0) { // the producer
    for ($i = 0; $i < $n; $i++) socket_write($in[$i % $threads][0], pack("N", $i));
    for ($t = 0; $t < $threads; $t++) socket_write($in[$t][0], pack("N", END));
    exit(0);
}
$total = $got = 0;
$from = array_column($out, 1);
$rest = array_fill(0, $threads, "");
while ($got < $n) {
    $ready = $from;
    $none = null;
    socket_select($ready, $none, $none, null);
    foreach ($ready as $t => $s) {
        $buf = $rest[$t] . socket_read($s, 4096);
        $whole = strlen($buf) & ~3;
        foreach (unpack("N*", substr($buf, 0, $whole)) ?: [] as $v) $total += $v;
        $got += $whole >> 2;
        $rest[$t] = substr($buf, $whole);
    }
}
foreach ($pids as $pid) pcntl_waitpid($pid, $status);
echo $total, "\n";
