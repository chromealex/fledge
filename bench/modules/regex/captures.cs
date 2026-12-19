// Sums a group over 5xx lines (System.Text.RegularExpressions, source-generated).
using System.Text.RegularExpressions;

var text = File.ReadAllText(Path.Combine(args[0], "log.txt"));
long count = 0, total = 0;
foreach (Match m in Re.Status().Matches(text))
{
    count++;
    total += long.Parse(m.Groups[1].ValueSpan);
}
Console.WriteLine($"{count} {total}");

static partial class Re
{
    [GeneratedRegex(@"status=5\d\d took=(\d+)ms")]
    public static partial Regex Status();
}
