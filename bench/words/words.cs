using System.Text;

var words = new List<string>();
long x = 42;
for (int i = 0; i < 3_000_000; i++)
{
    x = (x * 1103515245 + 12345) % 2147483648;
    words.Add(Word((int)((x / 64 % 300) * (x / 65536 % 300))));
}
string text = string.Join(' ', words);

var counts = new Dictionary<string, int>();
foreach (string w in text.Split(' '))
    counts[w] = counts.GetValueOrDefault(w) + 1;
var top = counts.OrderByDescending(p => p.Value).ThenBy(p => p.Key, StringComparer.Ordinal).ToList();
Console.WriteLine(top.Count);
foreach (var (w, n) in top.Take(10))
    Console.WriteLine($"{w} {n}");

static string Word(int n)
{
    var s = new StringBuilder();
    do
    {
        s.Append((char)('a' + n % 26));
        n /= 26;
    } while (n != 0);
    return s.ToString();
}
