int n = 800;
var a = new double[n * n];
var b = new double[n * n];
var c = new double[n * n];
for (int i = 0; i < n * n; i++)
{
    a[i] = i % 7;
    b[i] = i % 5;
}
for (int i = 0; i < n; i++)
{
    for (int k = 0; k < n; k++)
    {
        double x = a[i * n + k];
        for (int j = 0; j < n; j++)
            c[i * n + j] += x * b[k * n + j];
    }
}
Console.WriteLine((long)c.Sum());
