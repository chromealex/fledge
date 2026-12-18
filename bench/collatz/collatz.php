<?php
$best = 0;
$bestN = 0;
for ($i = 1; $i < 5000000; $i++) {
    $n = $i;
    $steps = 0;
    while ($n != 1) {
        if (($n & 1) == 0) {
            $n >>= 1;
        } else {
            $n = 3 * $n + 1;
        }
        $steps++;
    }
    if ($steps > $best) {
        $best = $steps;
        $bestN = $i;
    }
}
echo $bestN, "\n";
