// ptree: 10 binary trees of depth n built and counted with Task fork-join (a task per subtree above depth n - 8).
static class Ptree
{
    sealed class Node(Node? left, Node? right)
    {
        public readonly Node? Left = left, Right = right;
    }

    static Node Build(int d) => d == 0 ? new Node(null, null) : new Node(Build(d - 1), Build(d - 1));

    static long Count(Node t) => t.Left == null ? 1 : 1 + Count(t.Left) + Count(t.Right!);

    static async Task<Node> BuildAsync(int d, int k, int cut)
    {
        if (k >= cut) return Build(d);
        var left = Task.Run(() => BuildAsync(d - 1, k + 1, cut));
        var right = await BuildAsync(d - 1, k + 1, cut);
        return new Node(await left, right);
    }

    static async Task<long> CountAsync(Node t, int k, int cut)
    {
        if (k >= cut || t.Left == null) return Count(t);
        var left = Task.Run(() => CountAsync(t.Left, k + 1, cut));
        var right = await CountAsync(t.Right!, k + 1, cut);
        return 1 + await left + right;
    }

    public static void Run(string arg)
    {
        int n = int.Parse(arg);
        long total = 0;
        for (int r = 0; r < 10; r++)
        {
            var tree = Task.Run(() => BuildAsync(n, 0, n - 8)).GetAwaiter().GetResult();
            total += Task.Run(() => CountAsync(tree, 0, n - 8)).GetAwaiter().GetResult();
        }
        Console.WriteLine(total);
    }
}
