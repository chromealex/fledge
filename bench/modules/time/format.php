<?php
// Formats a million times in UTC; prints the total length and the last text.
$total = 0;
$last = "";
for ($i = 0; $i < 1000000; $i++) {
    $s = intdiv(1700000000000 + $i * 7919123, 1000);
    $last = gmdate("Y-m-d\\TH:i:s D M ", $s) . sprintf("%03d", (int)gmdate("z", $s) + 1);
    $total += strlen($last);
}
echo $total, "\n", $last, "\n";
