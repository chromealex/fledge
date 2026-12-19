<?php
// ptree: 10 binary trees of depth n; each time pcntl_fork THREADS children, which build and count their share of the
// subtrees below the top levels; counts come back over socket pairs.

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

function build(int $d): ?array
{
    return $d > 0 ? [build($d - 1), build($d - 1)] : null;
}

function count_nodes(?array $t): int
{
    return $t === null ? 1 : 1 + count_nodes($t[0]) + count_nodes($t[1]);
}

ini_set("memory_limit", "-1");
$n = (int)($argv[1] ?? 16);
$threads = (int)(getenv("THREADS") ?: 28);
$cut = 0; // fork the top levels: 2^cut subtrees, at least 4 per child
while ($cut < $n && (1 << $cut) < 4 * $threads) $cut++;
$total = 0;
for ($r = 0; $r < 10; $r++) {
    $counts = fork_all($threads, function (int $k) use ($n, $threads, $cut) {
        $c = 0;
        for ($s = $k; $s < (1 << $cut); $s += $threads) $c += count_nodes(build($n - $cut));
        return $c;
    });
    $total += (1 << $cut) - 1 + array_sum($counts);
}
echo $total, "\n";
