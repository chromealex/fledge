<?php
$text = file_get_contents($argv[1] . "/log.txt");
$count = preg_match_all('/status=5\d\d took=(\d+)ms/', $text, $m);
echo $count, " ", array_sum($m[1]), "\n";
