// psum: sum of the Collatz steps of 1..n with Parallel.For and thread-local sums.
static class Psum
{
    static long Steps(long x)
    {
        long s = 0;
        while (x != 1) { x = x % 2 == 0 ? x / 2 : 3 * x + 1; s++; }
        return s;
    }

    public static void Run(string arg)
    {
        long n = long.Parse(arg), total = 0;
        Parallel.For(1, n + 1, Program.Options, () => 0L, (i, _, local) => local + Steps(i),
                     local => Interlocked.Add(ref total, local));
        Console.WriteLine(total);
    }
}
