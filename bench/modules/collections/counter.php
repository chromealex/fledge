<?php
$c = [];
$x = 1;
for ($i = 0; $i < 5000000; $i++) {
    $x = $x * 48271 % 2147483647;
    $k = $x % 100000;
    $c[$k] = ($c[$k] ?? 0) + 1;
}
$n = count($c);
arsort($c);
echo $n, " ", implode(" ", array_slice(array_values($c), 0, 5)), "\n";
