<?php
// PHP arrays keep insertion order: unset and add again to make a key recent
$cap = 50000;
$l = [];
$x = 1;
$hits = 0;
for ($i = 0; $i < 3000000; $i++) {
    $x = $x * 48271 % 2147483647;
    $k = $x % 100000;
    if (isset($l[$k])) {
        $v = $l[$k];
        unset($l[$k]);
        $l[$k] = $v;
        $hits++;
    } else {
        if (count($l) >= $cap) unset($l[array_key_first($l)]);
        $l[$k] = $i;
    }
}
echo count($l), " ", $hits, "\n";
