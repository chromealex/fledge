<?php
// pmap: n slots out[i] = floor(sqrt(i)); pcntl_fork THREADS children, each fills its block of slots in its own
// SplFixedArray (SysV shared memory is capped at 4 MB on macOS) and sums it; sums come back over socket pairs.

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

ini_set("memory_limit", "-1");
$n = (int)($argv[1] ?? 10000000);
$threads = (int)(getenv("THREADS") ?: 28);
$sums = fork_all($threads, function (int $k) use ($n, $threads) {
    $lo = intdiv($n * $k, $threads);
    $hi = intdiv($n * ($k + 1), $threads);
    $out = new SplFixedArray($hi - $lo);
    for ($i = $lo; $i < $hi; $i++) $out[$i - $lo] = (int)sqrt($i);
    $s = 0;
    foreach ($out as $v) $s += $v;
    return $s;
});
echo array_sum($sums), "\n";
