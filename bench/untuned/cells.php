<?php
// See cells.fdg.
ini_set("memory_limit", "-1");
for ($i = 0; $i < (int)$argv[2]; $i++) {
    $f = fopen($argv[1], "r");
    $rows = [];
    while (($r = fgetcsv($f, null, ",", '"', "")) !== false) {
        $rows[] = $r;
    }
    fclose($f);
    $fields = $bytes = 0;
    foreach ($rows as $r) {
        $fields += count($r);
        foreach ($r as $x) {
            $bytes += strlen($x);
        }
    }
}
echo count($rows), " ", $fields, " ", $bytes, "\n";
