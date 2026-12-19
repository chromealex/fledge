// Parses 10 MB of JSON into values (System.Text.Json JsonDocument); prints the number of users, the sum of their ages and the number of tags.
using System.Text.Json;

var bytes = File.ReadAllBytes(Path.Combine(args[0], "data.json"));
using var doc = JsonDocument.Parse(bytes);
var users = doc.RootElement;
long ages = 0;
int tags = 0;
foreach (var u in users.EnumerateArray())
{
    ages += u.GetProperty("age").GetInt64();
    tags += u.GetProperty("tags").GetArrayLength();
}
Console.WriteLine($"{users.GetArrayLength()} {ages} {tags}");
