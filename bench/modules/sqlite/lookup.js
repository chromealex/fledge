// 100,000 lookups of a row by its key; prints the sum of the ages found.
const { DatabaseSync } = require("node:sqlite");
const db = new DatabaseSync(process.argv[2] + "/users.db");
const st = db.prepare("select age from users where id = ?");
let ages = 0;
for (let i = 0; i < 100000; i++) ages += st.get(1 + i * 7919 % 200000).age;
console.log(ages);
