using System.Text;

var csv = new StringBuilder();
long x = 42;
for (int i = 0; i < 1_000_000; i++)
{
    x = (x * 1103515245 + 12345) % 2147483648;
    csv.Append($"{i},item{x % 5000},{x / 5000 % 1000}\n");
}
string text = csv.ToString();
Console.WriteLine(text.Length);

int total = 0;
var outs = new List<string>();
foreach (string line in text.Trim().Split('\n'))
{
    string[] cells = line.Split(',');
    int price = int.Parse(cells[2]);
    if (price >= 100)
    {
        total += price;
        outs.Add(cells[1].ToUpperInvariant() + "=" + cells[2]);
    }
}
string result = string.Join(";", outs);
Console.WriteLine(total);
Console.WriteLine(result.Length);
Console.WriteLine(result[..60]);
