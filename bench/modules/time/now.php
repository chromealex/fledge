<?php
// Reads the wall clock and the monotonic clock 10 million times each.
$recent = 0;
$ok = 0;
$last = 0;
for ($i = 0; $i < 10000000; $i++) {
    if ((int)(microtime(true) * 1000) > 1600000000000) {
        $recent++;
    }
    $m = hrtime(true);
    if ($m >= $last) {
        $ok++;
    }
    $last = $m;
}
echo $recent, "\n", $ok, "\n";
