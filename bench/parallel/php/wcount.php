<?php
// wcount: the file is cut at whitespace into THREADS parts; pcntl_fork THREADS children, each counts its part with
// array_count_values and sends the map back serialized over a socket pair; the parent merges.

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
$path = $argv[1];
$threads = (int)(getenv("THREADS") ?: 28);
$size = filesize($path);
$f = fopen($path, "rb");
$cuts = [0];
for ($k = 1; $k < $threads; $k++) { // move each cut forward to the next whitespace byte
    $p = max(end($cuts), intdiv($size * $k, $threads));
    fseek($f, $p);
    while ($p < $size && !ctype_space(fgetc($f))) $p++;
    $cuts[] = $p;
}
$cuts[] = $size;
$maps = fork_all($threads, function (int $k) use ($path, $cuts) {
    $f = fopen($path, "rb");
    fseek($f, $cuts[$k]);
    $len = $cuts[$k + 1] - $cuts[$k];
    $text = $len > 0 ? fread($f, $len) : "";
    return array_count_values(preg_split('/[ \t\n\v\f\r]+/', $text, -1, PREG_SPLIT_NO_EMPTY));
});
$counts = array_shift($maps);
foreach ($maps as $m) {
    foreach ($m as $w => $c) $counts[$w] = ($counts[$w] ?? 0) + $c;
}
$top = [];
foreach ($counts as $w => $c) $top[] = [(string)$w, $c];
usort($top, fn($a, $b) => $b[1] <=> $a[1] ?: strcmp($a[0], $b[0]));
echo "words ", array_sum($counts), " distinct ", count($counts), "\n";
foreach (array_slice($top, 0, 10) as [$w, $c]) echo "$w $c\n";
