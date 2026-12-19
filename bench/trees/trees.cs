int top = 16;
var longLived = Build(top);
for (int depth = 4; depth <= top; depth += 4)
{
    int rounds = 1 << (top - depth + 4);
    int total = 0;
    for (int r = 0; r < rounds; r++)
        total += Size(Build(depth));
    Console.WriteLine($"{rounds} trees of depth {depth}: {total}");
}
Console.WriteLine(Size(longLived));

static Tree Build(int depth) => depth == 0 ? new Tree(null, null) : new Tree(Build(depth - 1), Build(depth - 1));

static int Size(Tree t) => t.Left is null ? 1 : 1 + Size(t.Left) + Size(t.Right!);

sealed record Tree(Tree? Left, Tree? Right);
