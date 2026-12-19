// 100,000 lookups of a row by its key; prints the sum of the ages found.
#:package Microsoft.Data.Sqlite@10.0.1
using Microsoft.Data.Sqlite;

using var db = new SqliteConnection($"Data Source={Path.Combine(args[0], "users.db")};Pooling=False");
db.Open();
using var cmd = db.CreateCommand();
cmd.CommandText = "select age from users where id = $id";
var id = cmd.Parameters.Add("$id", SqliteType.Integer);
long ages = 0;
for (long i = 0; i < 100000; i++)
{
    id.Value = 1 + i * 7919 % 200000;
    ages += (long)cmd.ExecuteScalar()!;
}
Console.WriteLine(ages);
