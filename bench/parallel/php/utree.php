<?php
// utree: an irregular tree; the parent walks the nodes at depth k < n - 8 itself, then hands the subtrees at depth
// n - 8 one at a time to whichever of THREADS forked children is free (socket pairs, stream_select); the children walk
// them by plain recursion and send back (nodes, sum) serialized.

const M = 0xFFFFFFFF;

// x * y mod 2^32 for 32-bit x, y: in halves, so that the product stays inside PHP's 64-bit int
function mul32(int $x, int $y): int
{
    return ($x * ($y & 0xFFFF) + ((($x * ($y >> 16)) & 0xFFFF) << 16)) & 0xFFFFFFFF;
}

function fmix32(int $x): int
{
    $x &= M;
    $x ^= $x >> 16;
    $x = mul32($x, 0x85EBCA6B);
    $x ^= $x >> 13;
    $x = mul32($x, 0xC2B2AE35);
    return $x ^ ($x >> 16);
}

function work(int $h): int
{
    $w = $h;
    for ($r = 0; $r < 100; $r++) $w = fmix32($w + $r);
    return $w;
}

function subtree(int $id, int $k, int $n, int &$nodes, int &$sum): void
{
    $h = fmix32($id);
    $nodes++;
    $sum += work($h);
    if ($k < $n) for ($c = 0; $c < $h % 5; $c++) subtree(($h + $c + 1) & M, $k + 1, $n, $nodes, $sum);
}

ini_set("memory_limit", "-1");
$n = (int)($argv[1] ?? 15);
$threads = (int)(getenv("THREADS") ?: 28);
$cut = max(0, $n - 8);
$nodes = $sum = 0;
$level = [1];
for ($k = 0; $k < $cut; $k++) { // the top of the tree, in the parent
    $next = [];
    foreach ($level as $id) {
        $h = fmix32($id);
        $nodes++;
        $sum += work($h);
        for ($c = 0; $c < $h % 5; $c++) $next[] = ($h + $c + 1) & M;
    }
    $level = $next;
}
$socks = [];
for ($t = 0; $t < $threads; $t++) {
    [$parent, $child] = stream_socket_pair(STREAM_PF_UNIX, STREAM_SOCK_STREAM, STREAM_IPPROTO_IP);
    if (($pid = pcntl_fork()) === 0) { // a child: walk each subtree it gets, answer "." for the next one, -1 ends
        fclose($parent);
        $a = $b = 0;
        while (($id = unpack("q", stream_get_contents($child, 8))[1]) >= 0) {
            subtree($id, $cut, $n, $a, $b);
            fwrite($child, ".");
        }
        fwrite($child, serialize([$a, $b]));
        exit(0);
    }
    fclose($child);
    $socks[$pid] = $parent;
}
$next = 0;
$busy = [];
foreach ($socks as $pid => $s) {
    fwrite($s, pack("q", $level[$next] ?? -1));
    if ($next++ < count($level)) $busy[$pid] = $s;
}
while ($busy) {
    $ready = $busy;
    $none = null;
    stream_select($ready, $none, $none, null);
    foreach ($ready as $pid => $s) {
        fread($s, 1);
        fwrite($s, pack("q", $level[$next] ?? -1));
        if ($next++ >= count($level)) unset($busy[$pid]);
    }
}
foreach ($socks as $pid => $s) {
    [$a, $b] = unserialize(stream_get_contents($s));
    $nodes += $a;
    $sum += $b;
    pcntl_waitpid($pid, $status);
}
echo "nodes $nodes sum $sum\n";
