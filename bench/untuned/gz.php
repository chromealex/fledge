<?php
// See gz.fdg.
ini_set("memory_limit", "-1");
[, $mode, $path, $n] = $argv;
$data = file_get_contents($path);
if ($mode === "save") {
    file_put_contents($n, gzencode($data, 6));
} else {
    for ($i = 0; $i < (int)$n; $i++) {
        $out = $mode === "pack" ? gzencode($data, 6) : gzdecode($data);
    }
    echo strlen($out), "\n";
}
