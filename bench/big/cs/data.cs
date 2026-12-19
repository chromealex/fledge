// Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.
using System.Text;

namespace Minidb;

// ---- random numbers and words ----
public sealed class Rng
{
    long state = 12345; // the fixed start state of the benchmark
    readonly string[] syllables = "ka lo mi ra to ne su vi de po ri an el or us ix".Split(' ');

    // next raw value, 0 .. 2^31-1
    public long Next()
    {
        state = (state * 1103515245 + 12345) % 2147483648;
        return state;
    }

    // a value in 0 .. n-1
    public int Rand(int n) => (int)(Next() / 256 % n);

    // k random syllables, the first letter in upper case
    public string Word(int k)
    {
        var w = new StringBuilder();
        for (int i = 0; i < k; i++)
        {
            w.Append(syllables[Rand(16)]);
        }
        w[0] = char.ToUpperInvariant(w[0]);
        return w.ToString();
    }

    // one item of a list of choices
    public string Pick(string[] choices) => choices[Rand(choices.Length)];
}

public sealed record Dataset(string Cities, string Customers, string Products, string Orders);

public static class Data
{
    const int NCities = 40;
    const int NCustomers = 30000;
    const int NProducts = 3000;
    const int NOrders = 300000;

    static readonly string[] Regions = ["north", "south", "east", "west", "center"];
    static readonly string[] Tiers = ["bronze", "silver", "gold", "platinum"];
    static readonly string[] Categories =
        ["books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office", "pets", "beauty"];
    static readonly string[] Statuses = ["new", "paid", "shipped", "returned"];

    static string Cities(Rng r)
    {
        var lines = new List<string> { "id:int,name:text,region:text,pop:int\n" };
        for (int i = 1; i < NCities + 1; i++)
        {
            int k = 2 + r.Rand(2);
            var name = r.Word(k);
            var region = r.Pick(Regions);
            int pop = 1000 + r.Rand(900000);
            lines.Add($"{i},{name},{region},{pop}\n");
        }
        return string.Concat(lines);
    }

    static string Customers(Rng r)
    {
        var lines = new List<string> { "id:int,name:text,city:int,age:int,tier:text\n" };
        for (int i = 1; i < NCustomers + 1; i++)
        {
            var first = r.Word(2);
            var last = r.Word(3);
            int city = 1 + r.Rand(NCities);
            int age = 18 + r.Rand(60);
            var t = r.Pick(Tiers);
            lines.Add($"{i},{first} {last},{city},{age},{t}\n");
        }
        return string.Concat(lines);
    }

    static string Products(Rng r)
    {
        var lines = new List<string> { "id:int,name:text,category:text,price:int,stock:int\n" };
        for (int i = 1; i < NProducts + 1; i++)
        {
            var name = r.Word(3);
            var cat = r.Pick(Categories);
            int price = 100 + r.Rand(50000);
            int stock = r.Rand(1000);
            lines.Add($"{i},{name},{cat},{price},{stock}\n");
        }
        return string.Concat(lines);
    }

    static string Orders(Rng r)
    {
        var lines = new List<string> { "id:int,cust:int,product:int,qty:int,day:int,status:text\n" };
        for (int i = 1; i < NOrders + 1; i++)
        {
            int cust = 1 + r.Rand(NCustomers);
            int product = 1 + r.Rand(NProducts);
            int qty = 1 + r.Rand(10);
            int day = r.Rand(365);
            var status = r.Pick(Statuses);
            lines.Add($"{i},{cust},{product},{qty},{day},{status}\n");
        }
        return string.Concat(lines);
    }

    // all four CSV texts, generated in the fixed order cities, customers, products, orders
    public static Dataset Generate()
    {
        var r = new Rng();
        var cities = Cities(r);
        var customers = Customers(r);
        var products = Products(r);
        var orders = Orders(r);
        return new Dataset(cities, customers, products, orders);
    }

    // ---- CSV loading: the first line is the schema "name:type,...", type int or text ----

    // parses a decimal integer with an optional leading minus sign
    public static long ParseLong(string s)
    {
        bool neg = false;
        int i = 0;
        if (s.Length > 0 && s[0] == '-')
        {
            neg = true;
            i = 1;
        }
        long v = 0;
        for (; i < s.Length; i++)
        {
            v = v * 10 + (s[i] - '0');
        }
        return neg ? -v : v;
    }

    // Creates a table from CSV text. Empty lines are skipped.
    public static Table Load(string name, string text)
    {
        var t = new Table(name);
        var lines = text.Split('\n');
        foreach (var part in lines[0].Split(','))
        {
            var nt = part.Split(':');
            Tables.AddColumn(t, nt[0], nt[1] == "text");
        }
        int n = t.Cols.Count;
        var ints = new long[n];
        var texts = new string[n];
        Array.Fill(texts, "");
        for (int l = 1; l < lines.Length; l++)
        {
            var line = lines[l];
            if (line.Length == 0)
            {
                continue;
            }
            var fields = line.Split(',');
            for (int i = 0; i < n; i++)
            {
                if (t.Cols[i].IsText)
                {
                    texts[i] = fields[i];
                }
                else
                {
                    ints[i] = ParseLong(fields[i]);
                }
            }
            Tables.AddRow(t, ints, texts);
        }
        return t;
    }
}
