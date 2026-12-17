<?php
// 20,000 inserts with parameters in one transaction; prints the count.
$c = pg_connect(trim(file_get_contents($argv[1] . "/url.txt")));
pg_query($c, "set client_min_messages to warning");
pg_query($c, "drop table if exists insert_php; create table insert_php(id serial primary key, name text, age int, score float8)");
pg_query($c, "begin");
pg_prepare($c, "ins", "insert into insert_php(name, age, score) values($1, $2, $3)");
for ($i = 0; $i < 20000; $i++) pg_execute($c, "ins", ["user$i", 18 + $i % 72, ($i % 10000) / 100.0]);
pg_query($c, "commit");
echo pg_fetch_row(pg_query($c, "select count(*) from insert_php"))[0], "\n";
