// .NET has no deque in its library: LinkedList<int> is the one with both ends (Queue<T> has only one)
var d = new LinkedList<int>();
long sum = 0;
for (int i = 0; i < 10_000_000; i++)
{
    d.AddLast(i);
    if (i % 3 == 0) d.AddFirst(i);
    if (i % 2 == 0 && d.First is { } f)
    {
        sum += f.Value;
        d.RemoveFirst();
    }
    if (i % 5 == 0 && d.Last is { } l)
    {
        sum += l.Value;
        d.RemoveLast();
    }
}
Console.WriteLine($"{d.Count} {sum}");
