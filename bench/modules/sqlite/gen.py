"""Writes users.db: 200,000 users (id, name, age, score) for the query and lookup workloads."""
import os, random, sqlite3, sys

random.seed(1)
path = os.path.join(sys.argv[1], "users.db")
if os.path.exists(path):
    os.remove(path)
db = sqlite3.connect(path)
db.execute("create table users(id integer primary key, name text not null, age int not null, score real not null)")
db.executemany("insert into users(name, age, score) values(?, ?, ?)",
               ((f"user{i}", random.randrange(18, 90), random.randrange(10000) / 100) for i in range(200000)))
db.commit()
db.close()
