<?php
// Logs 200,000 messages with a field to a file as JSON lines (error_log, json_encode); prints the number of lines.
$path = $argv[1] . "/json.log";
file_put_contents($path, "");
for ($i = 0; $i < 200000; $i++) {
    $t = DateTime::createFromFormat("U.u", sprintf("%.6F", microtime(true)));
    error_log(json_encode(["time" => $t->format("Y-m-d\TH:i:s.v\Z"), "level" => "warn", "msg" => 'slow "request"', "n" => (string)$i]) . "\n", 3, $path);
}
echo count(file($path)), "\n";
