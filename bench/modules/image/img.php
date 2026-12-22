<?php
// image workloads in PHP with GD; see img.fdg. GD keeps pixels as truecolor with 7-bit alpha.
[$work, $dir] = [$argv[1], $argv[2]];
$img = $work === "png-read" ? imagecreatefrompng("$dir/big.png") : imagecreatefromjpeg("$dir/big.jpg");
$w = imagesx($img); $h = imagesy($img);
if ($work === "resize") {
    $s = imagescale($img, 1000, 750, IMG_BILINEAR_FIXED);
    $m = imagescale($img, 2000, 1500, IMG_BILINEAR_FIXED);
    echo imagesx($s), "x", imagesy($s), " ", imagesx($m), "x", imagesy($m), "\n";
} elseif ($work === "png-small") {
    ob_start();
    imagepng($img, null, 9); // RGB: alpha is written only after imagesavealpha
    echo strlen(ob_get_clean()), "\n";
} elseif ($work === "png-write" || $work === "jpeg-write") {
    ob_start();
    $work === "png-write" ? imagepng($img) : imagejpeg($img, null, 91);
    echo strlen(ob_get_clean()) > 0 ? "true" : "false", "\n";
} else {
    echo $w, "x", $h, "\n";
}
