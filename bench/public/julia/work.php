<?php
function fib($n) {
    return $n < 2 ? $n : fib($n - 1) + fib($n - 2);
}

function quick(&$a, $lo, $hi) {
    $i = $lo;
    $j = $hi;
    $pivot = $a[intdiv($lo + $hi, 2)];
    while ($i <= $j) {
        while ($a[$i] < $pivot) ++$i;
        while ($a[$j] > $pivot) --$j;
        if ($i <= $j) {
            $tmp = $a[$i];
            $a[$i++] = $a[$j];
            $a[$j--] = $tmp;
        }
    }
    if ($lo < $j) quick($a, $lo, $j);
    if ($i < $hi) quick($a, $i, $hi);
}

$n = (int)$argv[2];
$rounds = (int)$argv[3];
switch ($argv[1]) {
case 'iteration_pi_sum':
    $last = 1.0;
    $total = 0.0;
    for ($r = 0; $r < $rounds; ++$r) {
        $stop = $n + (int)$last;
        $last = 0.0;
        for ($i = 1; $i < $stop; ++$i) {
            $k = (float)$i;
            $last += 1.0 / ($k * $k);
        }
        $total += $last;
    }
    printf("%.17g\n", $total);
    break;
case 'recursion_fibonacci':
    $last = $total = 0;
    for ($r = 0; $r < $rounds; ++$r) {
        $last = fib($n + $last % 5);
        $total += $last;
    }
    echo $total, "\n";
    break;
default:
    $a = array_fill(0, $n, 0.0);
    $seed = 17;
    $digest = 0;
    for ($r = 0; $r < $rounds; ++$r) {
        for ($i = 0; $i < $n; ++$i) {
            $seed = $seed * 48271 % 2147483647;
            $a[$i] = $seed / 2147483648.0;
        }
        quick($a, 0, $n - 1);
        for ($i = 0; $i < $n; ++$i)
            $digest += (int)($a[$i] * 2147483648.0) * ($i + 1);
        $digest %= 2147483647;
    }
    echo $digest, "\n";
}
