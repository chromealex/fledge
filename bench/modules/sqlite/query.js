// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
const { DatabaseSync } = require("node:sqlite");
const db = new DatabaseSync(process.argv[2] + "/users.db");
const st = db.prepare("select id, name, age, score from users");
let ages = 0, names = 0, score = 0;
for (let k = 0; k < 5; k++) {
  for (const r of st.iterate()) {
    names += r.name.length;
    ages += r.age;
    score += r.score;
  }
}
console.log(ages);
console.log(names);
console.log(Math.trunc(score));
