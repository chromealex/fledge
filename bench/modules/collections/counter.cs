// Dictionary<int, int>
var c = new Dictionary<int, int>();
long x = 1;
for (int i = 0; i < 5_000_000; i++)
{
    x = x * 48271 % 2147483647;
    var k = (int)(x % 100_000);
    c[k] = c.GetValueOrDefault(k) + 1;
}
var counts = c.Values.ToArray();
Array.Sort(counts, (a, b) => b.CompareTo(a));
Console.WriteLine(c.Count + " " + string.Join(" ", counts[..5]));
