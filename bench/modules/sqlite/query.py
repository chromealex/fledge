# Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
import sqlite3, sys

db = sqlite3.connect(sys.argv[1] + "/users.db")
ages = names = 0
score = 0.0
for _ in range(5):
    for _id, name, age, s in db.execute("select id, name, age, score from users"):
        names += len(name)
        ages += age
        score += s
print(ages)
print(names)
print(int(score))
