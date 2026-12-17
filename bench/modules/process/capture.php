<?php
// Runs `cat` on a 20 MB file 10 times and keeps its output (proc_open); prints the total length.
function run(array $cmd): string {
    $p = proc_open($cmd, [1 => ["pipe", "w"], 2 => ["pipe", "w"]], $pipes);
    $out = stream_get_contents($pipes[1]);
    stream_get_contents($pipes[2]);
    proc_close($p);
    return $out;
}

$total = 0;
for ($i = 0; $i < 10; $i++) {
    $total += strlen(run(["cat", $argv[1] . "/big.txt"]));
}
echo $total, "\n";
