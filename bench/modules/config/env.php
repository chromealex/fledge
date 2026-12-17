<?php
// Reads a .env file of 200,000 variables by hand (PHP has no .env reader); prints their number and the total length of the values.
$env = [];
foreach (file($argv[1] . "/app.env", FILE_IGNORE_NEW_LINES) as $line) {
    $line = trim($line);
    if ($line === "" || $line[0] === "#") {
        continue;
    }
    if (str_starts_with($line, "export ")) {
        $line = substr($line, 7);
    }
    [$k, $v] = explode("=", $line, 2);
    $v = trim($v);
    if (strlen($v) >= 2 && ($v[0] === '"' || $v[0] === "'") && $v[-1] === $v[0]) {
        $v = substr($v, 1, -1);
    }
    $env[trim($k)] = $v;
}
$total = 0;
foreach ($env as $v) {
    $total += strlen($v);
}
echo count($env), " ", $total, "\n";
