<?php
// Trigonometry over 5 million points.
$s = 0.0;
for ($i = 0; $i < 5000000; $i++) {
    $x = $i * 0.000002;
    $s += sin($x) * cos($x) + tan($x * 0.1) + atan2($x, 1.0 + $x) + hypot($x, 2.0) + asin(sin($x) * 0.5);
}
echo intval($s), "\n";
