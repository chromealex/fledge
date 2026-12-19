// Text output: result tables and the final region report.
namespace Minidb;

public static class Report
{
    const int MaxShown = 20;

    static string RTrim(string s) => s.TrimEnd(' ');

    public static string PadRight(string s, int w) => s + new string(' ', w - s.Length);

    public static string PadLeft(string s, int w) => new string(' ', w - s.Length) + s;

    // text of a cell of the result: column c of stored row r
    static string Cell(Result res, int c, int r) => res.IsText[c] ? res.Texts[c][r] : res.Ints[c][r].ToString();

    // The lines printed for the result of a statement.
    public static List<string> FormatResult(Result res)
    {
        if (res.Err.Length > 0)
        {
            return [$"error: {res.Err}"];
        }
        if (!res.IsTable)
        {
            return res.Lines;
        }
        int n = res.Order.Count;
        int shown = Math.Min(n, MaxShown);
        int nc = res.Names.Count;
        var widths = new int[nc];
        for (int c = 0; c < nc; c++)
        {
            int w = res.Names[c].Length;
            for (int i = 0; i < shown; i++)
            {
                w = Math.Max(w, Cell(res, c, res.Order[i]).Length);
            }
            widths[c] = w;
        }
        var lines = new List<string>();
        var head = new List<string>();
        var rule = new List<string>();
        for (int c = 0; c < nc; c++)
        {
            head.Add(PadRight(res.Names[c], widths[c]));
            rule.Add(new string('-', widths[c]));
        }
        lines.Add(RTrim(string.Join(" | ", head)));
        lines.Add(string.Join("-+-", rule));
        for (int i = 0; i < shown; i++)
        {
            var cells = new List<string>();
            for (int c = 0; c < nc; c++)
            {
                var s = Cell(res, c, res.Order[i]);
                cells.Add(res.IsText[c] ? PadRight(s, widths[c]) : PadLeft(s, widths[c]));
            }
            lines.Add(RTrim(string.Join(" | ", cells)));
        }
        if (n > MaxShown)
        {
            lines.Add("...");
        }
        lines.Add($"({n} rows)");
        return lines;
    }

    // cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
    public static string Dollars(long cents)
    {
        var sign = "";
        long v = cents;
        if (v < 0)
        {
            sign = "-";
            v = -v;
        }
        return $"{sign}{v / 100}.{v % 100:D2}";
    }

    static Table TableNamed(Db db, string name) => db.Tables[Tables.FindTable(db, name)];

    // Customers and revenue per region, computed with the table functions directly.
    public static List<string> RegionReport(Db db)
    {
        string[] regions = ["north", "south", "east", "west", "center"];
        var cities = TableNamed(db, "cities");
        var customers = TableNamed(db, "customers");
        var products = TableNamed(db, "products");
        var orders = TableNamed(db, "orders");

        // city id -> region number
        var cityRegion = new Dictionary<long, int>();
        int cId = Tables.ColIndex(cities, "id");
        int cRegion = Tables.ColIndex(cities, "region");
        foreach (var r in Tables.LiveRows(cities))
        {
            var name = Tables.GetText(cities, r, cRegion);
            for (int i = 0; i < regions.Length; i++)
            {
                if (regions[i] == name)
                {
                    cityRegion[Tables.GetInt(cities, r, cId)] = i;
                }
            }
        }

        // customer id -> region number, and customers per region
        var custRegion = new Dictionary<long, int>();
        var counts = new int[regions.Length];
        int kId = Tables.ColIndex(customers, "id");
        int kCity = Tables.ColIndex(customers, "city");
        foreach (var r in Tables.LiveRows(customers))
        {
            long city = Tables.GetInt(customers, r, kCity);
            if (cityRegion.TryGetValue(city, out int reg))
            {
                custRegion[Tables.GetInt(customers, r, kId)] = reg;
                counts[reg]++;
            }
        }

        // product id -> price
        var price = new Dictionary<long, long>();
        int pId = Tables.ColIndex(products, "id");
        int pPrice = Tables.ColIndex(products, "price");
        foreach (var r in Tables.LiveRows(products))
        {
            price[Tables.GetInt(products, r, pId)] = Tables.GetInt(products, r, pPrice);
        }

        var revenue = new long[regions.Length];
        int oCust = Tables.ColIndex(orders, "cust");
        int oProduct = Tables.ColIndex(orders, "product");
        int oQty = Tables.ColIndex(orders, "qty");
        int oStatus = Tables.ColIndex(orders, "status");
        foreach (var r in Tables.LiveRows(orders))
        {
            if (Tables.GetText(orders, r, oStatus) == "returned")
            {
                continue;
            }
            long cust = Tables.GetInt(orders, r, oCust);
            long product = Tables.GetInt(orders, r, oProduct);
            if (custRegion.TryGetValue(cust, out int reg) && price.TryGetValue(product, out long p))
            {
                revenue[reg] += p * Tables.GetInt(orders, r, oQty);
            }
        }

        var lines = new List<string> { "== report" };
        for (int i = 0; i < regions.Length; i++)
        {
            lines.Add($"{regions[i]}: customers={counts[i]} revenue={Dollars(revenue[i])}");
        }
        return lines;
    }
}
