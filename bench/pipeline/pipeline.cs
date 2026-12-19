int[] xs = Enumerable.Range(0, 5_000_000).Select(i => (int)((long)i * 7919 % 1000003)).ToArray();
long total = 0;
for (int r = 1; r < 21; r++)
{
    int low = r * 40000;
    total += xs.Where(x => x > low).Sum(x => (long)(x * r % 1000));
}
Console.WriteLine(total);
