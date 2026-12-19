// Reads 10 MB of JSON into records and writes them back as compact JSON (System.Text.Json, source-generated); prints its size in bytes.
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;

var json = new Json(new JsonSerializerOptions
{
    PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
    Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping, // non-ASCII as it is, like serde
});
var bytes = File.ReadAllBytes(Path.Combine(args[0], "data.json"));
var users = JsonSerializer.Deserialize(bytes, json.ListUser)!;
Console.WriteLine(JsonSerializer.SerializeToUtf8Bytes(users, json.ListUser).Length);

record Address(string City, string Zip, string Line);

record User(long Id, string Name, string Email, int Age, double Score, bool Active, List<string> Tags, Address Address, string? Note);

[JsonSerializable(typeof(List<User>))]
partial class Json : JsonSerializerContext;
