// pipe: producer -> bounded Channel(1024) -> THREADS workers (mix) -> bounded Channel(1024) -> collector sums.
using System.Threading.Channels;

static class Pipe
{
    static uint Mix(uint h)
    {
        for (int k = 0; k < 100; k++) h = h * 1664525 + 1013904223;
        return h;
    }

    public static void Run(string arg) => RunAsync(int.Parse(arg)).GetAwaiter().GetResult();

    static async Task RunAsync(int n)
    {
        var input = Channel.CreateBounded<uint>(1024);
        var output = Channel.CreateBounded<uint>(1024);
        var producer = Task.Run(async () =>
        {
            for (uint i = 0; i < n; i++) await input.Writer.WriteAsync(i);
            input.Writer.Complete();
        });
        var workers = Enumerable.Range(0, Program.Threads).Select(_ => Task.Run(async () =>
        {
            await foreach (var x in input.Reader.ReadAllAsync()) await output.Writer.WriteAsync(Mix(x));
        })).ToArray();
        long total = 0;
        for (int i = 0; i < n; i++) total += await output.Reader.ReadAsync();
        await producer;
        await Task.WhenAll(workers);
        Console.WriteLine(total);
    }
}
