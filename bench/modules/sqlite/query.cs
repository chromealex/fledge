// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
#:package Microsoft.Data.Sqlite@10.0.1
using Microsoft.Data.Sqlite;

using var db = new SqliteConnection($"Data Source={Path.Combine(args[0], "users.db")};Pooling=False");
db.Open();
long ages = 0, names = 0;
double score = 0;
for (int round = 0; round < 5; round++)
{
    using var cmd = db.CreateCommand();
    cmd.CommandText = "select id, name, age, score from users";
    using var r = cmd.ExecuteReader();
    while (r.Read())
    {
        names += r.GetString(1).Length;
        ages += r.GetInt64(2);
        score += r.GetDouble(3);
    }
}
Console.WriteLine($"{ages}\n{names}\n{(long)score}");
