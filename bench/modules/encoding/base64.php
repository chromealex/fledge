<?php
// Base64 of 32 MB and back; prints the length of the text and whether the bytes came back.
$data = file_get_contents($argv[1] . "/data.bin");
$text = base64_encode($data);
$back = base64_decode($text, true);
echo strlen($text), "\n", $back === $data ? "true" : "false", "\n";
