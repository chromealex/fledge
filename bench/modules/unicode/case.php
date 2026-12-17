<?php
// Upper and lower case of 16 MB of text in nine scripts; prints the lengths in bytes.
$text = file_get_contents($argv[1] . "/text.txt");
echo strlen(mb_strtoupper($text, "UTF-8")), "\n", strlen(mb_strtolower($text, "UTF-8")), "\n";
