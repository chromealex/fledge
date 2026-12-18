<?php
$text = file_get_contents($argv[1] . "/log.txt");
echo preg_match_all('/timeout|refused/i', $text), "\n";
