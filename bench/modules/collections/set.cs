// HashSet<int>
var s = new HashSet<int>();
long x = 1;
for (int i = 0; i < 2_000_000; i++)
{
    x = x * 48271 % 2147483647;
    s.Add((int)(x % 1_000_000));
}
int hits = 0;
for (int i = 0; i < 2_000_000; i++)
{
    x = x * 48271 % 2147483647;
    if (s.Contains((int)(x % 1_000_000))) hits++;
}
for (int i = 0; i < 500_000; i++)
{
    x = x * 48271 % 2147483647;
    s.Remove((int)(x % 1_000_000));
}
Console.WriteLine($"{s.Count} {hits}");
