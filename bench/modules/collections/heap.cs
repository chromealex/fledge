// PriorityQueue<int, int> (a min-heap)
var h = new PriorityQueue<int, int>();
long x = 1, sum = 0;
for (int i = 0; i < 2_000_000; i++)
{
    x = x * 48271 % 2147483647;
    int v = (int)(x % 1_000_000_000);
    h.Enqueue(v, v);
    if (i % 2 == 1) sum += h.Dequeue();
}
int prev = -1;
bool sorted = true;
while (h.TryDequeue(out int e, out _))
{
    if (e < prev) sorted = false;
    prev = e;
    sum += e;
}
Console.WriteLine($"{sum} {(sorted ? "true" : "false")}");
