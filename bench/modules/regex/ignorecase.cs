// Counts (?i)timeout|refused (System.Text.RegularExpressions, source-generated).
using System.Text.RegularExpressions;

var text = File.ReadAllText(Path.Combine(args[0], "log.txt"));
Console.WriteLine(Re.Problem().Count(text));

static partial class Re
{
    [GeneratedRegex("timeout|refused", RegexOptions.IgnoreCase)]
    public static partial Regex Problem();
}
