// Counts IPv4 addresses with \b (System.Text.RegularExpressions, source-generated).
using System.Text.RegularExpressions;

var text = File.ReadAllText(Path.Combine(args[0], "log.txt"));
Console.WriteLine(Re.Ip().Count(text));

static partial class Re
{
    [GeneratedRegex(@"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b")]
    public static partial Regex Ip();
}
