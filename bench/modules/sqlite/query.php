<?php
// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
$db = new SQLite3($argv[1] . "/users.db");
$ages = 0; $names = 0; $score = 0.0;
for ($k = 0; $k < 5; $k++) {
    $r = $db->query("select id, name, age, score from users");
    while ($row = $r->fetchArray(SQLITE3_NUM)) {
        $names += strlen($row[1]);
        $ages += $row[2];
        $score += $row[3];
    }
}
echo "$ages\n$names\n", intval($score), "\n";
