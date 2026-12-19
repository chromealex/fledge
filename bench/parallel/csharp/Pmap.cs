// pmap: out[i] = floor(sqrt(i)) filled with Parallel.For, then summed with Parallel.For and thread-local sums.
static class Pmap
{
    public static void Run(string arg)
    {
        int n = int.Parse(arg);
        var output = new int[n];
        Parallel.For(0, n, Program.Options, i => output[i] = (int)Math.Sqrt(i));
        long total = 0;
        Parallel.For(0, n, Program.Options, () => 0L, (i, _, local) => local + output[i],
                     local => Interlocked.Add(ref total, local));
        Console.WriteLine(total);
    }
}
