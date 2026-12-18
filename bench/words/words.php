<?php
// Counts the words of a generated text and prints the most frequent ones.
function word(int $k): string
{
    $s = "";
    $n = $k;
    while (true) {
        $s .= chr(ord("a") + $n % 26);
        $n = intdiv($n, 26);
        if ($n == 0) {
            return $s;
        }
    }
}

$words = [];
$x = 42;
for ($i = 0; $i < 3000000; $i++) {
    $x = ($x * 1103515245 + 12345) % 2147483648;
    $words[] = word((intdiv($x, 64) % 300) * (intdiv($x, 65536) % 300));
}
$text = implode(" ", $words);

$counts = array_count_values(explode(" ", $text));
$top = array_map("strval", array_keys($counts)); // a word like "123" would be an int key
usort($top, fn($a, $b) => $counts[$b] <=> $counts[$a] ?: strcmp($a, $b));
echo count($top), "\n";
foreach (array_slice($top, 0, 10) as $w) {
    echo $w, " ", $counts[$w], "\n";
}
