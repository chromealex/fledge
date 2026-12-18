<?php
$f = fopen($argv[1] . "/sales.csv", "r");
$rows = [];
while (($r = fgetcsv($f, null, ",", '"', "")) !== false) {
    $rows[] = $r;
}
echo count($rows), " ", count(array_filter($rows, fn($r) => $r[6] !== "")), "\n";
