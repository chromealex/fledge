<?php
// Reads all 50,000 rows of a table four times; prints the sums of ages, of name lengths and of scores.
$c = pg_connect(trim(file_get_contents($argv[1] . "/url.txt")));
pg_prepare($c, "q", "select id, name, age, score from users");
$ages = 0; $names = 0; $score = 0.0;
for ($k = 0; $k < 4; $k++) {
    $r = pg_execute($c, "q", []);
    while ($row = pg_fetch_row($r)) {
        $names += strlen($row[1]);
        $ages += (int)$row[2];
        $score += (float)$row[3];
    }
}
echo "$ages\n$names\n", intval($score), "\n";
