<?php
// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
$path = $argv[1] . "/insert-php.db";
@unlink($path);
$db = new SQLite3($path);
$db->exec("create table users(id integer primary key, name text not null, age int not null, score real not null)");
$db->exec("begin");
$st = $db->prepare("insert into users(name, age, score) values(?, ?, ?)");
for ($i = 0; $i < 200000; $i++) {
    $st->bindValue(1, "user$i", SQLITE3_TEXT);
    $st->bindValue(2, 18 + $i % 72, SQLITE3_INTEGER);
    $st->bindValue(3, ($i % 10000) / 100.0, SQLITE3_FLOAT);
    $st->execute();
    $st->reset();
}
$db->exec("commit");
echo $db->querySingle("select count(*) from users"), "\n";
