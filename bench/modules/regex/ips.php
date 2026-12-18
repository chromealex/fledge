<?php
$text = file_get_contents($argv[1] . "/log.txt");
echo preg_match_all('/\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b/', $text), "\n";
