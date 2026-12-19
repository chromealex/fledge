<?php
// See pic.fdg. GD, which keeps pixels as truecolor with 7-bit alpha.
[, $mode, $path, $n] = $argv;
$load = fn() => imagecreatefromstring(file_get_contents($path));
$img = $load();
function write($img, $kind) {
    ob_start();
    if ($kind !== "jpeg") {
        imagesavealpha($img, $kind === "png"); // false: RGB
        imagepng($img);
    } else {
        imagejpeg($img, null, 91);
    }
    return ob_get_clean();
}
if (str_starts_with($mode, "save-")) {
    file_put_contents($n, write($img, substr($mode, 5)));
} elseif ($mode === "level") {
    imagesavealpha($img, false);
    for ($i = 0; $i < (int)$n; $i++) {
        $start = hrtime(true);
        ob_start();
        imagepng($img, null, (int)$argv[4]);
        $out = ob_get_clean();
        $t[] = hrtime(true) - $start;
    }
    sort($t);
    echo strlen($out), " ", $t[intdiv(count($t), 2)] / 1e6, "\n";
} elseif ($mode === "read") {
    for ($i = 1; $i < (int)$n; $i++) {
        $img = $load();
    }
    echo imagesx($img), "x", imagesy($img), "\n";
} else {
    for ($i = 0; $i < (int)$n; $i++) {
        $out = write($img, $mode);
    }
    echo strlen($out), "\n";
}
