<?php
// Packs the first 8 MB of a log as 2,000 files of 4 KB into a zip archive, then reads all files back.
$dir = $argv[1];
$text = file_get_contents("$dir/log.txt");
$path = "$dir/php.zip";
$z = new ZipArchive();
$z->open($path, ZipArchive::CREATE | ZipArchive::OVERWRITE);
for ($i = 0; $i < 2000; $i++) $z->addFromString("logs/part$i.txt", substr($text, $i * 4096, 4096));
$z->close();
$z = new ZipArchive();
$z->open($path, ZipArchive::RDONLY);
$total = 0;
for ($i = 0; $i < $z->numFiles; $i++) $total += strlen($z->getFromIndex($i));
$z->close();
echo "2000\n$total\n";
