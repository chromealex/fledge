<?php
// psum: sum of the Collatz steps of 1..n; pcntl_fork THREADS children, child k takes every THREADS-th chunk of 4096,
// sums come back over socket pairs.

function fork_all(int $threads, callable $work): array
{
    $socks = [];
    for ($k = 0; $k < $threads; $k++) {
        [$parent, $child] = stream_socket_pair(STREAM_PF_UNIX, STREAM_SOCK_STREAM, STREAM_IPPROTO_IP);
        $pid = pcntl_fork();
        if ($pid === 0) {
            fclose($parent);
            fwrite($child, serialize($work($k)));
            exit(0);
        }
        fclose($child);
        $socks[$pid] = $parent;
    }
    $results = [];
    foreach ($socks as $pid => $s) {
        $results[] = unserialize(stream_get_contents($s));
        pcntl_waitpid($pid, $status);
    }
    return $results;
}

function steps(int $x): int
{
    $s = 0;
    while ($x != 1) {
        $x = $x % 2 == 0 ? $x >> 1 : 3 * $x + 1;
        $s++;
    }
    return $s;
}

ini_set("memory_limit", "-1");
$n = (int)($argv[1] ?? 300000);
$threads = (int)(getenv("THREADS") ?: 28);
$chunk = 4096;
$sums = fork_all($threads, function (int $k) use ($n, $threads, $chunk) {
    $s = 0;
    for ($lo = 1 + $k * $chunk; $lo <= $n; $lo += $threads * $chunk) {
        for ($i = $lo, $hi = min($lo + $chunk - 1, $n); $i <= $hi; $i++) $s += steps($i);
    }
    return $s;
});
echo array_sum($sums), "\n";
