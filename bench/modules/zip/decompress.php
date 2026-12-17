<?php
// Reads a gzip file of a 32 MB log and counts the requests with status 404.
$text = gzdecode(file_get_contents($argv[1] . "/log.txt.gz"));
echo strlen($text), "\n", substr_count($text, "\" 404 "), "\n";
