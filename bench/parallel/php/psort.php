<?php
// psort: pcntl_fork THREADS children, each makes and sorts one block of a[i] = fmix32(i) >> 1 and sends it back
// packed over a socket pair; the parent merges the sorted blocks pairwise.

function fork_all(int $threads, callable $work): array
{
    $socks = [];
    for ($k = 0; $k < $threads; $k++) {
        [$parent, $child] = stream_socket_pair(STREAM_PF_UNIX, STREAM_SOCK_STREAM, STREAM_IPPROTO_IP);
        $pid = pcntl_fork();
        if ($pid === 0) {
            fclose($parent);
            fwrite($child, pack("V*", ...$work($k)));
            exit(0);
        }
        fclose($child);
        $socks[$pid] = $parent;
    }
    $results = [];
    foreach ($socks as $pid => $s) {
        $results[] = array_values(unpack("V*", stream_get_contents($s)));
        pcntl_waitpid($pid, $status);
    }
    return $results;
}

// x * y mod 2^32 for 32-bit x, y: in halves, so that the product stays inside PHP's 64-bit int
function mul32(int $x, int $y): int
{
    return ($x * ($y & 0xFFFF) + ((($x * ($y >> 16)) & 0xFFFF) << 16)) & 0xFFFFFFFF;
}

function fmix32(int $x): int
{
    $x ^= $x >> 16;
    $x = mul32($x, 0x85EBCA6B);
    $x ^= $x >> 13;
    $x = mul32($x, 0xC2B2AE35);
    return $x ^ ($x >> 16);
}

function merge(array $a, array $b): array
{
    $out = [];
    $i = $j = 0;
    $na = count($a);
    $nb = count($b);
    while ($i < $na && $j < $nb) $out[] = $a[$i] <= $b[$j] ? $a[$i++] : $b[$j++];
    while ($i < $na) $out[] = $a[$i++];
    while ($j < $nb) $out[] = $b[$j++];
    return $out;
}

ini_set("memory_limit", "-1");
$n = (int)($argv[1] ?? 5000000);
$threads = (int)(getenv("THREADS") ?: 28);
$runs = fork_all($threads, function (int $k) use ($n, $threads) {
    $a = [];
    for ($i = intdiv($n * $k, $threads), $hi = intdiv($n * ($k + 1), $threads); $i < $hi; $i++) $a[] = fmix32($i) >> 1;
    sort($a);
    return $a;
});
while (count($runs) > 1) {
    $next = [];
    for ($i = 0; $i < count($runs); $i += 2) $next[] = isset($runs[$i + 1]) ? merge($runs[$i], $runs[$i + 1]) : $runs[$i];
    $runs = $next;
}
$a = $runs[0];
echo implode(" ", [array_sum($a), $a[0], $a[intdiv($n, 4)], $a[intdiv($n, 2)], $a[intdiv(3 * $n, 4)], $a[$n - 1]]), "\n";
