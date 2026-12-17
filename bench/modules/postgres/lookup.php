<?php
// 20,000 lookups of a row by its key; prints the sum of the ages found.
$c = pg_connect(trim(file_get_contents($argv[1] . "/url.txt")));
pg_prepare($c, "q", "select age from users where id = $1");
$ages = 0;
for ($i = 0; $i < 20000; $i++) $ages += (int)pg_fetch_row(pg_execute($c, "q", [1 + $i * 7919 % 50000]))[0];
echo "$ages\n";
