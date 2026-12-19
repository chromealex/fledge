// The http workload in C#: ASP.NET Core minimal API on Kestrel; the thread pool is limited to THREADS
// (DOTNET_PROCESSOR_COUNT = THREADS from bench.py, and ThreadPool.SetMaxThreads). Usage: server PORT
var threads = int.Parse(Environment.GetEnvironmentVariable("THREADS") ?? "28");
ThreadPool.SetMinThreads(threads, threads);
ThreadPool.SetMaxThreads(threads, threads);
var builder = WebApplication.CreateSlimBuilder();
builder.Logging.ClearProviders();
builder.WebHost.UseUrls($"http://127.0.0.1:{args[0]}");
var app = builder.Build();
app.MapGet("/", () => "Hello, World!");
app.Run();
