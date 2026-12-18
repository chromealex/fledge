<?php
// Reads 10 MB of JSON into class instances; prints the number of users, the sum of their ages and the number of tags.
final class Address {
    public function __construct(public string $city, public string $zip, public string $line) {}
}

final class User {
    public function __construct(
        public int $id, public string $name, public string $email, public int $age, public float $score,
        public bool $active, public array $tags, public Address $address, public ?string $note,
    ) {}
}

$users = [];
foreach (json_decode(file_get_contents($argv[1] . "/data.json"), true, 512, JSON_THROW_ON_ERROR) as $d) {
    $d["address"] = new Address(...$d["address"]);
    $users[] = new User(...$d);
}
$ages = 0;
$tags = 0;
foreach ($users as $u) {
    $ages += $u->age;
    $tags += count($u->tags);
}
echo count($users), " ", $ages, " ", $tags, "\n";
