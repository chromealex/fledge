<?php
// Code points, display width and letters of 16 MB of text in nine scripts.
$text = file_get_contents($argv[1] . "/text.txt");
echo mb_strlen($text, "UTF-8"), "\n", mb_strwidth($text, "UTF-8"), "\n", preg_match_all('/\p{L}/u', $text), "\n";
