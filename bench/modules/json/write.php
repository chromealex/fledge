<?php
// Reads 10 MB of JSON into class instances and writes them back as compact JSON; prints its size in bytes.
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
echo strlen(json_encode($users, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR)), "\n";
