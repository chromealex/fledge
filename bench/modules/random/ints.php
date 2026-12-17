<?php
// 50 million dice of 1 to 100 from a seeded generator; prints ten times their mean.
mt_srand(42);
$n = 50000000;
$sum = 0;
for ($i = 0; $i < $n; $i++) {
    $sum += mt_rand(1, 100);
}
echo intdiv($sum * 10 + intdiv($n, 2), $n), "\n";
