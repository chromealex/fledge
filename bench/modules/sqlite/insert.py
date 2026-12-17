# 200,000 inserts with parameters in one transaction into a new database file; prints the count.
import os, sqlite3, sys

path = sys.argv[1] + "/insert-python.db"
if os.path.exists(path):
    os.remove(path)
db = sqlite3.connect(path)
db.execute("create table users(id integer primary key, name text not null, age int not null, score real not null)")
with db:
    for i in range(200000):
        db.execute("insert into users(name, age, score) values(?, ?, ?)", (f"user{i}", 18 + i % 72, (i % 10000) / 100.0))
print(db.execute("select count(*) from users").fetchone()[0])
