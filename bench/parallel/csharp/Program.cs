// bench/parallel C#: dispatch `parallel WORKLOAD ARG`; shared helpers (THREADS, fmix32).
static class Program
{
    public static readonly int Threads = int.TryParse(Environment.GetEnvironmentVariable("THREADS"), out var t) ? t : 28;
    public static readonly ParallelOptions Options = new() { MaxDegreeOfParallelism = Threads };

    public static uint Fmix32(uint x)
    {
        x ^= x >> 16; x *= 0x85EBCA6B; x ^= x >> 13; x *= 0xC2B2AE35; x ^= x >> 16;
        return x;
    }

    static void Main(string[] args)
    {
        // DOTNET_PROCESSOR_COUNT sizes the pool; this caps it so blocking never makes it grow past THREADS
        ThreadPool.SetMaxThreads(Threads, Threads);
        Action<string> run = args[0] switch
        {
            "psum" => Psum.Run, "pmap" => Pmap.Run, "pipe" => Pipe.Run, "ptree" => Ptree.Run,
            "psort" => Psort.Run, "wcount" => Wcount.Run, "utree" => Utree.Run,
            _ => throw new ArgumentException($"unknown workload {args[0]}"),
        };
        run(args[1]);
    }
}
