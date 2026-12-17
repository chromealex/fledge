<?php
// Parses 10 MB of JSON into values; prints the number of users, the sum of their ages and the number of tags.
$users = json_decode(file_get_contents($argv[1] . "/data.json"), true, 512, JSON_THROW_ON_ERROR);
$ages = 0;
$tags = 0;
foreach ($users as $u) {
    $ages += $u["age"];
    $tags += count($u["tags"]);
}
echo count($users), " ", $ages, " ", $tags, "\n";
