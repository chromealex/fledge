var people = new List<Person>();
long x = 42;
for (int id = 0; id < 1_000_000; id++)
{
    x = (x * 1103515245 + 12345) % 2147483648;
    people.Add(new Person(id, (int)(x / 1024 % 100000), $"user{x % 900000}"));
}
people = people.OrderByDescending(p => p.Score).ToList();
Console.WriteLine(Check(people));
people = people.OrderBy(p => p.Name, StringComparer.Ordinal).ToList();
Console.WriteLine(Check(people));

static long Check(List<Person> people) => people.Aggregate(0L, (h, p) => (h * 31 + p.Id) % 1000000007);

record Person(int Id, int Score, string Name);
