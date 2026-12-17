# 100,000 lookups of a row by its key; prints the sum of the ages found.
import sqlite3, sys

db = sqlite3.connect(sys.argv[1] + "/users.db")
ages = 0
for i in range(100000):
    ages += db.execute("select age from users where id = ?", (1 + i * 7919 % 200000,)).fetchone()[0]
print(ages)
