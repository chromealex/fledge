<?php
// See walk.fdg.
ini_set("memory_limit", "-1");
function walk($v, array &$n): void {
    if (is_object($v)) {
        $n[0]++;
        foreach ($v as $k => $x) {
            $n[6] += strlen((string)$k);
            walk($x, $n);
        }
    } elseif (is_array($v)) {
        $n[1]++;
        foreach ($v as $x) {
            walk($x, $n);
        }
    } elseif (is_string($v)) {
        $n[2]++;
        $n[6] += strlen($v);
    } elseif (is_bool($v)) {
        $n[4]++;
    } elseif ($v === null) {
        $n[5]++;
    } else {
        $n[3]++;
    }
}
$text = file_get_contents($argv[1]);
for ($i = 0; $i < (int)$argv[2]; $i++) {
    $n = [0, 0, 0, 0, 0, 0, 0];
    walk(json_decode($text, false, 600, JSON_THROW_ON_ERROR), $n);
}
echo implode(" ", $n), "\n";
