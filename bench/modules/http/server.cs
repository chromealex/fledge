// The benchmark server in C#: ASP.NET Core minimal API on Kestrel, the slim builder of the AOT template.
// Usage: server PORT (threads: DOTNET_PROCESSOR_COUNT)
#:sdk Microsoft.NET.Sdk.Web
using System.Text.Json.Serialization;

var builder = WebApplication.CreateSlimBuilder(args);
builder.Logging.ClearProviders(); // no log line per request
builder.Services.ConfigureHttpJsonOptions(o => o.SerializerOptions.TypeInfoResolverChain.Insert(0, AppJson.Default));
var app = builder.Build();
app.MapGet("/", () => "Hello, World!");
app.MapGet("/items", (int? n) =>
{
    var items = new Item[n ?? 10];
    for (int i = 0; i < items.Length; i++)
        items[i] = new Item(i, $"item {i}", i * 1.5, ["a", "b"]);
    return items;
});
app.Run($"http://0.0.0.0:{args[0]}");

record Item(long Id, string Name, double Price, string[] Tags);

[JsonSerializable(typeof(Item[]))]
partial class AppJson : JsonSerializerContext;
