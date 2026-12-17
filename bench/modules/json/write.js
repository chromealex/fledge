// Reads 10 MB of JSON into class instances and writes them back as compact JSON; prints its size in bytes.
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
console.log(Buffer.byteLength(JSON.stringify(users)));
