<?php
$f = fopen($argv[1] . "/sales.csv", "r");
fgetcsv($f, null, ",", '"', "");
$rows = 0;
$qty = 0;
while (($r = fgetcsv($f, null, ",", '"', "")) !== false) {
    $rows++;
    $qty += (int)$r[4];
}
echo $rows, " ", $qty, "\n";
