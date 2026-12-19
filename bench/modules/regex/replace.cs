// Masks e-mail addresses (System.Text.RegularExpressions, source-generated).
using System.Text.RegularExpressions;

var text = File.ReadAllText(Path.Combine(args[0], "log.txt"));
Console.WriteLine(Re.Email().Replace(text, "<email>").Length);

static partial class Re
{
    [GeneratedRegex(@"\w+@example\.com")]
    public static partial Regex Email();
}
