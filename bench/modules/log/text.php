<?php
// Logs 200,000 messages with a field to a file (error_log; a quarter left out by the level); prints the number of lines.
$path = $argv[1] . "/text.log";
file_put_contents($path, "");
const DEBUG = 0, INFO = 1;
function logline(int $level, string $msg): void {
    global $path;
    if ($level < INFO) {
        return;
    }
    $t = DateTime::createFromFormat("U.u", sprintf("%.6F", microtime(true)));
    error_log($t->format("Y-m-d\TH:i:s.v\Z") . " " . ["DEBUG", "INFO "][$level] . " $msg\n", 3, $path);
}
for ($i = 0; $i < 200000; $i++) {
    if ($i % 4 == 0) {
        logline(DEBUG, "skipped $i");
    } else {
        logline(INFO, "request done n=$i");
    }
}
echo count(file($path)), "\n";
