// SortedDictionary has no range search, so a SortedSet of (key, value) ordered by key (a red-black tree with GetViewBetween)
var m = new SortedSet<(int Key, int Value)>(Comparer<(int Key, int Value)>.Create((a, b) => a.Key.CompareTo(b.Key)));
long x = 1;
for (int i = 0; i < 500_000; i++)
{
    x = x * 48271 % 2147483647;
    var k = (int)(x % 2_000_000);
    m.Remove((k, 0));
    m.Add((k, i));
}
long found = 0, sum = 0;
for (int i = 0; i < 500_000; i++)
{
    x = x * 48271 % 2147483647;
    if (m.TryGetValue(((int)(x % 2_000_000), 0), out var e))
    {
        found++;
        sum += e.Value;
    }
}
for (int i = 0; i < 100_000; i++)
{
    x = x * 48271 % 2147483647;
    m.Remove(((int)(x % 2_000_000), 0));
}
long inside = 0;
for (int i = 0; i < 10_000; i++)
{
    x = x * 48271 % 2147483647;
    var lo = (int)(x % 2_000_000);
    inside += m.GetViewBetween((lo, 0), (lo + 999, 0)).Count;
}
long check = 0, n = 0;
foreach (var (k, _) in m)
{
    n++;
    check += k * (n % 7);
}
Console.WriteLine($"{m.Count} {found} {sum} {inside} {check}");
