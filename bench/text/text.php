<?php
// Writes a million lines of CSV into one text, then splits, changes and joins them.
$csv = "";
$x = 42;
for ($i = 0; $i < 1000000; $i++) {
    $x = ($x * 1103515245 + 12345) % 2147483648;
    $csv .= $i . ",item" . ($x % 5000) . "," . (intdiv($x, 5000) % 1000) . "\n";
}
echo strlen($csv), "\n";

$total = 0;
$out = [];
foreach (explode("\n", trim($csv)) as $line) {
    $cells = explode(",", $line);
    $price = (int)$cells[2];
    if ($price >= 100) {
        $total += $price;
        $out[] = strtoupper($cells[1]) . "=" . $cells[2];
    }
}
$result = implode(";", $out);
echo $total, "\n";
echo strlen($result), "\n";
echo substr($result, 0, 60), "\n";
