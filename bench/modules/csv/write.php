<?php
$cities = ["Oslo", "Riga", "Lisbon", "Kyoto", "Austin"];
$notes = ["", "paid", "cash, card", 'said "later"', "two\nlines"];
$out = fopen("php://memory", "w+");
fputcsv($out, ["id", "city", "amount", "note"], ",", '"', "", "\n");
for ($i = 0; $i < 1000000; $i++) {
    fputcsv($out, [$i, $cities[$i % 5], sprintf("%d.%d", $i % 5000, $i % 100), $notes[$i % 5]], ",", '"', "", "\n");
}
echo ftell($out), "\n";
