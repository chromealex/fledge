<?php
// terminal workloads in PHP with ANSI codes in strings and preg_replace; see term.fdg.
[$work, $n] = [$argv[1], (int)$argv[2]];
$total = 0;
for ($i = 0; $i < $n; $i++) {
    if ($work === "style") {
        $s = "\e[32m\e[1mitem $i\e[0m\e[0m \e[44m$i\e[0m";
        $total += strlen(preg_replace('/\e\[[0-?]*[ -\/]*[@-~]/', '', $s));
    } else {
        $part = $n > 0 ? min($i / $n, 1.0) : 0.0;
        $full = (int)($part * 40);
        $total += strlen(sprintf("[%s%s] %3d%%", str_repeat("=", $full), str_repeat(" ", 40 - $full), (int)($part * 100)));
    }
}
echo $total, "\n";
