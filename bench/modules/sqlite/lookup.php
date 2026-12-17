<?php
// 100,000 lookups of a row by its key; prints the sum of the ages found.
$db = new SQLite3($argv[1] . "/users.db");
$st = $db->prepare("select age from users where id = ?");
$ages = 0;
for ($i = 0; $i < 100000; $i++) {
    $st->bindValue(1, 1 + $i * 7919 % 200000, SQLITE3_INTEGER);
    $ages += $st->execute()->fetchArray(SQLITE3_NUM)[0];
    $st->reset();
}
echo "$ages\n";
