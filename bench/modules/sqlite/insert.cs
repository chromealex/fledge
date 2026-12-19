// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
#:package Microsoft.Data.Sqlite@10.0.1
using Microsoft.Data.Sqlite;

var path = Path.Combine(args[0], "insert-cs.db");
File.Delete(path);
using var db = new SqliteConnection($"Data Source={path};Pooling=False");
db.Open();
using (var create = db.CreateCommand())
{
    create.CommandText = "create table users(id integer primary key, name text not null, age int not null, score real not null)";
    create.ExecuteNonQuery();
}
using (var tx = db.BeginTransaction())
{
    using var cmd = db.CreateCommand();
    cmd.CommandText = "insert into users(name, age, score) values($name, $age, $score)";
    var name = cmd.Parameters.Add("$name", SqliteType.Text);
    var age = cmd.Parameters.Add("$age", SqliteType.Integer);
    var score = cmd.Parameters.Add("$score", SqliteType.Real);
    for (long i = 0; i < 200000; i++)
    {
        name.Value = $"user{i}";
        age.Value = 18 + i % 72;
        score.Value = (i % 10000) / 100.0;
        cmd.ExecuteNonQuery();
    }
    tx.Commit();
}
using var count = db.CreateCommand();
count.CommandText = "select count(*) from users";
Console.WriteLine((long)count.ExecuteScalar()!);
