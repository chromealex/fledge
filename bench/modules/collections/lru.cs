// The usual C# LRU: a LinkedList in use order and a Dictionary to its nodes
const int Cap = 50_000;
var order = new LinkedList<(int Key, int Value)>();
var idx = new Dictionary<int, LinkedListNode<(int Key, int Value)>>();
long x = 1;
int hits = 0;
for (int i = 0; i < 3_000_000; i++)
{
    x = x * 48271 % 2147483647;
    int k = (int)(x % 100_000);
    if (idx.TryGetValue(k, out var node))
    {
        order.Remove(node);
        order.AddFirst(node);
        hits++;
        continue;
    }
    if (idx.Count >= Cap)
    {
        idx.Remove(order.Last!.Value.Key);
        order.RemoveLast();
    }
    idx[k] = order.AddFirst((k, i));
}
Console.WriteLine($"{idx.Count} {hits}");
