<?php
// Shuffles 10 million numbers five times and picks from them; prints the sum, which shuffling keeps.
mt_srand(1);
$items = range(0, 9999999);
for ($k = 0; $k < 5; $k++) {
    shuffle($items);
}
$picked = 0;
for ($k = 0; $k < 1000000; $k++) {
    $picked += $items[array_rand($items)];
}
echo array_sum($items), "\n", $picked > 0 ? "true" : "false", "\n";
