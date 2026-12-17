// Parses 10 MB of JSON into values; prints the number of users, the sum of their ages and the number of tags.
const fs = require("fs");

const users = JSON.parse(fs.readFileSync(process.argv[2] + "/data.json", "utf8"));
let ages = 0, tags = 0;
for (const u of users) {
  ages += u.age;
  tags += u.tags.length;
}
console.log(users.length, ages, tags);
