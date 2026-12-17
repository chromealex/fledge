<?php
// Hex of 32 MB and back; prints the length of the text and whether the bytes came back.
$data = file_get_contents($argv[1] . "/data.bin");
$text = bin2hex($data);
$back = hex2bin($text);
echo strlen($text), "\n", $back === $data ? "true" : "false", "\n";
