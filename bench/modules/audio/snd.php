<?php
// audio workloads in PHP with plain arrays of floats (doubles, not f32); see snd.fdg.
const RATE = 44100;
function tone(float $freq, int $shape): array {
    $out = []; $step = $freq / RATE; $ph = 0.0;
    for ($i = 0; $i < RATE; $i++) {
        $v = match ($shape) { 1 => $ph < 0.5 ? 1.0 : -1.0, 2 => 2 * $ph - 1, 3 => $ph < 0.5 ? 4 * $ph - 1 : 3 - 4 * $ph, default => sin(2 * M_PI * $ph) };
        $out[] = $v;
        $ph += $step;
        $ph -= floor($ph);
    }
    return $out;
}
function total(array $s): int { $t = 0.0; foreach ($s as $x) $t += $x; return (int)($t * 1000.0); }
[$work, $n] = [$argv[1], (int)$argv[2]];
if ($work === "tones") {
    $t = 0;
    for ($i = 0; $i < $n; $i++) $t += total(tone(100 + ($i % 50) * 10, $i % 4));
    echo $t, "\n";
} else {
    $parts = [];
    for ($i = 0; $i < 8; $i++) $parts[] = tone(220 + $i * 55, $i % 4);
    $frames = RATE * 60;
    $track = array_fill(0, $frames * 2, 0.0);
    for ($i = 0; $i < $n; $i++) {
        $at = (int)floor((($i % 59) + ($i % 7) * 0.1) * RATE + 0.5);
        $src = $parts[$i % 8];
        $end = min(RATE, $frames - $at);
        for ($f = 0; $f < $end; $f++) {
            $v = $src[$f] * 0.01;
            $track[($at + $f) * 2] += $v;
            $track[($at + $f) * 2 + 1] += $v;
        }
    }
    foreach ($track as $k => $x) $track[$k] = $x * 0.5;
    echo total($track), "\n";
}
