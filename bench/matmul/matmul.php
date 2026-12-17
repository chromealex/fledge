<?php
$n = 800;
$a = [];
$b = [];
for ($i = 0; $i < $n * $n; $i++) {
    $a[] = (float)($i % 7);
    $b[] = (float)($i % 5);
}
$c = array_fill(0, $n * $n, 0.0);
for ($i = 0; $i < $n; $i++) {
    for ($k = 0; $k < $n; $k++) {
        $x = $a[$i * $n + $k];
        for ($j = 0; $j < $n; $j++) {
            $c[$i * $n + $j] += $x * $b[$k * $n + $j];
        }
    }
}
echo (int)array_sum($c), "\n";
