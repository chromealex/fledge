// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
const fs = require("node:fs"), { DatabaseSync } = require("node:sqlite");
const path = process.argv[2] + "/insert-js.db";
fs.rmSync(path, { force: true });
const db = new DatabaseSync(path);
db.exec("create table users(id integer primary key, name text not null, age int not null, score real not null)");
db.exec("begin");
const st = db.prepare("insert into users(name, age, score) values(?, ?, ?)");
for (let i = 0; i < 200000; i++) st.run(`user${i}`, 18 + i % 72, (i % 10000) / 100);
db.exec("commit");
console.log(db.prepare("select count(*) as n from users").get().n);
