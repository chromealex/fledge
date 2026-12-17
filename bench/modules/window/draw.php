<?php
// window workloads in PHP with GD on a truecolor image; see draw.fdg. GD draws by its own rules and keeps
// 7-bit alpha, so its checksum differs.
[$work, $frames] = [$argv[1], (int)$argv[2]];
$W = 1280; $H = 720;
$img = imagecreatetruecolor($W, $H);
imagealphablending($img, true);
$sprite = imagecreatetruecolor(32, 32);
imagealphablending($sprite, false);
imagesavealpha($sprite, true);
for ($y = 0; $y < 32; $y++)
    for ($x = 0; $x < 32; $x++)
        imagesetpixel($sprite, $x, $y, imagecolorallocatealpha($sprite, $x * 8, $y * 8, 0x80, 127 - intdiv(($x + $y) * 4, 2)));
for ($f = 0; $f < $frames; $f++) {
    imagefilledrectangle($img, 0, 0, $W - 1, $H - 1, 0x102030);
    if ($work === "shapes") {
        for ($i = 0; $i < 300; $i++) {
            $x = ($i * 37 + $f * 3) % 1300 - 20; $y = ($i * 53 + $f) % 740 - 20;
            imagefilledrectangle($img, $x, $y, $x + 10 + $i % 90 - 1, $y + 8 + $i % 60 - 1, ($i * 0x10101 + $f) & 0xFFFFFF);
        }
        for ($i = 0; $i < 100; $i++)
            imageline($img, ($i * 13 + $f) % 1280, ($i * 7) % 720, ($i * 29 + 400) % 1280, ($i * 31 + $f * 2) % 720, 0xFFFFFF - $i);
        for ($i = 0; $i < 50; $i++) {
            $r = 5 + $i % 30;
            imagefilledellipse($img, ($i * 97 + $f * 5) % 1280, ($i * 61 + $f) % 720, 2 * $r + 1, 2 * $r + 1, 0x00FF00 + $i * 3);
        }
    } else {
        for ($i = 0; $i < 400; $i++)
            imagecopy($img, $sprite, ($i * 41 + $f * 7) % 1300 - 16, ($i * 23 + $f * 3) % 740 - 16, 0, 0, 32, 32);
    }
}
$s = 0;
for ($y = 0; $y < $H; $y++)
    for ($x = 0; $x < $W; $x++)
        $s = ($s * 31 + imagecolorat($img, $x, $y)) % 1099511627776;
echo $s, "\n";
