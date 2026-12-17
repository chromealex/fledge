<?php
// gzip of a 32 MB log and back; prints the size and whether the text came back.
$text = file_get_contents($argv[1] . "/log.txt");
$back = gzdecode(gzencode($text, 6));
echo strlen($back), "\n", $back === $text ? "true" : "false", "\n";
