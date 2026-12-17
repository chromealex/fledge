<?php
// Writes 4 million u32 (little endian) and f64 (big endian) numbers as bytes, then reads them back.
$n = 4000000;
$parts = [];
for ($i = 0; $i < $n; $i++) {
    $parts[] = pack("V", ($i * 2654435761) & 0xFFFFFFFF) . pack("E", $i * 0.5);
}
$data = implode("", $parts);
$ints = 0;
$floats = 0.0;
for ($k = 0; $k < $n; $k++) {
    $at = $k * 12;
    $ints += unpack("V", $data, $at)[1];
    $floats += unpack("E", $data, $at + 4)[1];
}
echo strlen($data), "\n", $ints, "\n", intval($floats), "\n";
