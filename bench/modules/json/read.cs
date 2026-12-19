// Reads 10 MB of JSON straight into records (System.Text.Json, source-generated); prints the number of users, the sum of their ages and the number of tags.
using System.Text.Json;
using System.Text.Json.Serialization;

var bytes = File.ReadAllBytes(Path.Combine(args[0], "data.json"));
var users = JsonSerializer.Deserialize(bytes, Json.Default.ListUser)!;
Console.WriteLine($"{users.Count} {users.Sum(u => (long)u.Age)} {users.Sum(u => u.Tags.Count)}");

record Address(string City, string Zip, string Line);

record User(long Id, string Name, string Email, int Age, double Score, bool Active, List<string> Tags, Address Address, string? Note);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase)]
[JsonSerializable(typeof(List<User>))]
partial class Json : JsonSerializerContext;
