<?php
// Runs `echo` 1,000 times and keeps what it writes (proc_open); prints the total length.
function run(array $cmd): string {
    $p = proc_open($cmd, [1 => ["pipe", "w"], 2 => ["pipe", "w"]], $pipes);
    $out = stream_get_contents($pipes[1]);
    stream_get_contents($pipes[2]);
    proc_close($p);
    return $out;
}

$total = 0;
for ($i = 0; $i < 1000; $i++) {
    $total += strlen(run(["echo", "run", (string)$i]));
}
echo $total, "\n";
