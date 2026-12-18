<?php
// Filters, changes and adds up five million numbers, 20 times with another limit.
$xs = array_map(fn($i) => $i * 7919 % 1000003, range(0, 4999999));
$total = 0;
for ($r = 1; $r <= 20; $r++) {
    $low = $r * 40000;
    $total += array_sum(array_map(fn($x) => $x * $r % 1000, array_filter($xs, fn($x) => $x > $low)));
}
echo $total, "\n";
