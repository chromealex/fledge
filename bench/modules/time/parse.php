<?php
// Parses a million times with offsets; prints the sum of their seconds.
$sum = 0;
foreach (file($argv[1] . "/times.txt", FILE_IGNORE_NEW_LINES) as $line) {
    $sum += DateTime::createFromFormat("Y-m-d\\TH:i:sO", $line)->getTimestamp();
}
echo $sum, "\n";
