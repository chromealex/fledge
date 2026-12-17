<?php
// 50 million floats from 0 to 1; prints a hundred times their mean.
mt_srand(7);
$n = 50000000;
$sum = 0.0;
for ($i = 0; $i < $n; $i++) {
    $sum += mt_rand() / (mt_getrandmax() + 1);
}
echo intval($sum / $n * 100.0 + 0.5), "\n";
