<?php
$h = new SplMinHeap();
$x = 1;
$sum = 0;
for ($i = 0; $i < 2000000; $i++) {
    $x = $x * 48271 % 2147483647;
    $h->insert($x % 1000000000);
    if ($i % 2 == 1) $sum += $h->extract();
}
$prev = -1;
$ok = true;
while (!$h->isEmpty()) {
    $v = $h->extract();
    if ($v < $prev) $ok = false;
    $prev = $v;
    $sum += $v;
}
echo $sum, " ", $ok ? "true" : "false", "\n";
