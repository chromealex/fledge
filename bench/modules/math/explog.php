<?php
// Powers, logarithms and rounding over 5 million points.
$s = 0.0;
for ($i = 0; $i < 5000000; $i++) {
    $x = $i * 0.000002;
    $s += pow($x, 1.5) + exp(-$x) + log($x + 1.0) + log($x + 1.0, 2) + log10($x + 1.0) + round($x * 3.7) + ceil($x) + (int)(-$x);
}
echo intval($s), "\n";
