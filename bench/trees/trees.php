<?php
// Builds and walks many binary trees (the "binary trees" benchmark).
class Tree
{
    public function __construct(public array $kids)
    {
    }
}

function build(int $depth): Tree
{
    if ($depth == 0) {
        return new Tree([]);
    }
    return new Tree([build($depth - 1), build($depth - 1)]);
}

function size(Tree $t): int
{
    if (!$t->kids) {
        return 1;
    }
    return 1 + size($t->kids[0]) + size($t->kids[1]);
}

$top = 16;
$long = build($top);
for ($depth = 4; $depth <= $top; $depth += 4) {
    $rounds = 1 << ($top - $depth + 4);
    $total = 0;
    for ($i = 0; $i < $rounds; $i++) {
        $total += size(build($depth));
    }
    echo "$rounds trees of depth $depth: $total\n";
}
echo size($long), "\n";
