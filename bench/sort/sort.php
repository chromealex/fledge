<?php
// Sorts a million people by score, then by name.
class Person
{
    public function __construct(public int $id, public int $score, public string $name)
    {
    }
}

function check(array $people): int
{
    $h = 0;
    foreach ($people as $p) {
        $h = ($h * 31 + $p->id) % 1000000007;
    }
    return $h;
}

$people = [];
$x = 42;
for ($i = 0; $i < 1000000; $i++) {
    $x = ($x * 1103515245 + 12345) % 2147483648;
    $people[] = new Person($i, intdiv($x, 1024) % 100000, "user" . ($x % 900000));
}
usort($people, fn($a, $b) => $b->score <=> $a->score);
echo check($people), "\n";
usort($people, fn($a, $b) => strcmp($a->name, $b->name));
echo check($people), "\n";
