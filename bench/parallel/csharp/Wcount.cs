// wcount: words of a file counted in THREADS chunks with per-thread Dictionary (span lookups), merged pairwise in parallel.
using System.Runtime.InteropServices;
using System.Text;

static class Wcount
{
    static bool IsSpace(byte b) => b == ' ' || (b >= 9 && b <= 13);

    static Dictionary<string, int> CountChunk(byte[] data, int lo, int hi, ref long words)
    {
        var counts = new Dictionary<string, int>(StringComparer.Ordinal);
        var lookup = counts.GetAlternateLookup<ReadOnlySpan<char>>();
        var buf = new char[64];
        long n = 0;
        int i = lo;
        while (true)
        {
            while (i < hi && IsSpace(data[i])) i++;
            if (i >= hi) break;
            int start = i;
            while (i < hi && !IsSpace(data[i])) i++;
            if (i - start > buf.Length) buf = new char[i - start];
            int len = Encoding.Latin1.GetChars(data.AsSpan(start, i - start), buf);
            CollectionsMarshal.GetValueRefOrAddDefault(lookup, buf.AsSpan(0, len), out _)++;
            n++;
        }
        words = n;
        return counts;
    }

    public static void Run(string path)
    {
        var data = File.ReadAllBytes(path);
        int t = Program.Threads;
        // chunk bounds moved forward to the next whitespace so that no word is split
        var bounds = new int[t + 1];
        bounds[t] = data.Length;
        for (int k = 1; k < t; k++)
        {
            int b = Math.Max(bounds[k - 1], (int)((long)data.Length * k / t));
            while (b < data.Length && !IsSpace(data[b])) b++;
            bounds[k] = b;
        }
        var maps = new Dictionary<string, int>[t];
        var words = new long[t];
        Parallel.For(0, t, Program.Options, k => maps[k] = CountChunk(data, bounds[k], bounds[k + 1], ref words[k]));

        // merged pairwise in parallel, halving the number of maps each round
        while (maps.Length > 1)
        {
            var round = maps;
            maps = new Dictionary<string, int>[(round.Length + 1) / 2];
            Parallel.For(0, round.Length / 2, Program.Options, k =>
            {
                foreach (var (w, c) in round[2 * k + 1]) CollectionsMarshal.GetValueRefOrAddDefault(round[2 * k], w, out _) += c;
                maps[k] = round[2 * k];
            });
            if (round.Length % 2 == 1) maps[^1] = round[^1];
        }
        var total = maps[0];
        var top = total.OrderByDescending(kv => kv.Value).ThenBy(kv => kv.Key, StringComparer.Ordinal).Take(10);
        var sb = new StringBuilder($"words {words.Sum()} distinct {total.Count}\n");
        foreach (var (w, c) in top) sb.Append($"{w} {c}\n");
        Console.Write(sb);
    }
}
