// utree: an irregular tree, a Task per child while depth < n - 8 (awaited fork-join), plain recursion below.
static class Utree
{
    static (long Nodes, long Sum) Node(uint id, int k, int n)
    {
        uint h = Program.Fmix32(id), w = h;
        for (uint r = 0; r < 100; r++) w = Program.Fmix32(w + r);
        long nodes = 1, sum = w;
        if (k < n)
            for (uint c = 0; c < h % 5; c++)
            {
                var (cn, cs) = Node(h + c + 1, k + 1, n);
                nodes += cn; sum += cs;
            }
        return (nodes, sum);
    }

    static async Task<(long Nodes, long Sum)> NodeAsync(uint id, int k, int n)
    {
        if (k >= n - 8) return Node(id, k, n);
        uint h = Program.Fmix32(id), w = h;
        for (uint r = 0; r < 100; r++) w = Program.Fmix32(w + r);
        var children = new Task<(long, long)>[h % 5];
        for (uint c = 0; c < children.Length; c++)
        {
            uint child = h + c + 1;
            children[c] = Task.Run(() => NodeAsync(child, k + 1, n));
        }
        long nodes = 1, sum = w;
        foreach (var (cn, cs) in await Task.WhenAll(children)) { nodes += cn; sum += cs; }
        return (nodes, sum);
    }

    public static void Run(string arg)
    {
        int n = int.Parse(arg);
        var (nodes, sum) = Task.Run(() => NodeAsync(1, 0, n)).GetAwaiter().GetResult();
        Console.WriteLine($"nodes {nodes} sum {sum}");
    }
}
