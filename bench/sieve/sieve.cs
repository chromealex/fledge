int n = 50_000_000;
var composite = new bool[n + 1];
int count = 0;
for (int i = 2; i <= n; i++)
{
    if (!composite[i])
    {
        count++;
        for (long j = (long)i * i; j <= n; j += i)
            composite[j] = true;
    }
}
Console.WriteLine(count);
