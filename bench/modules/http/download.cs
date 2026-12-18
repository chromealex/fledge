// Downloads URL N times with HttpClient and prints the bytes. Usage: download URL N
using var client = new HttpClient();
long total = 0;
for (int i = 0; i < int.Parse(args[1]); i++)
    total += (await client.GetByteArrayAsync(args[0])).Length;
Console.WriteLine(total);
