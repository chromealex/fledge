<?php
$d = new SplDoublyLinkedList();
$sum = 0;
for ($i = 0; $i < 10000000; $i++) {
    $d->push($i);
    if ($i % 3 == 0) $d->unshift($i);
    if ($i % 2 == 0) $sum += $d->isEmpty() ? 0 : $d->shift();
    if ($i % 5 == 0) $sum += $d->isEmpty() ? 0 : $d->pop();
}
echo count($d), " ", $sum, "\n";
