<?php
class Sale
{
    public function __construct(
        public int $id, public string $name, public string $city, public float $amount,
        public int $qty, public string $date, public string $note,
    ) {
    }
}

$f = fopen($argv[1] . "/sales.csv", "r");
$head = fgetcsv($f, null, ",", '"', "");
$sales = [];
while (($r = fgetcsv($f, null, ",", '"', "")) !== false) {
    $r = array_combine($head, $r);
    $sales[] = new Sale((int)$r["id"], $r["name"], $r["city"], (float)$r["amount"], (int)$r["qty"], $r["date"], $r["note"]);
}
$cents = 0;
$qty = 0;
foreach ($sales as $s) {
    $cents += (int)floor($s->amount * 100 + 0.5);
    $qty += $s->qty;
}
echo count($sales), " ", $cents, " ", $qty, "\n";
