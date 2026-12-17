// Reads 10 MB of JSON into class instances; prints the number of users, the sum of their ages and the number of tags.
const fs = require("fs");

class Address {
  constructor(d) {
    this.city = d.city;
    this.zip = d.zip;
    this.line = d.line;
  }
}

class User {
  constructor(d) {
    this.id = d.id;
    this.name = d.name;
    this.email = d.email;
    this.age = d.age;
    this.score = d.score;
    this.active = d.active;
    this.tags = d.tags;
    this.address = new Address(d.address);
    this.note = d.note;
  }
}

const users = JSON.parse(fs.readFileSync(process.argv[2] + "/data.json", "utf8")).map((d) => new User(d));
let ages = 0, tags = 0;
for (const u of users) {
  ages += u.age;
  tags += u.tags.length;
}
console.log(users.length, ages, tags);
