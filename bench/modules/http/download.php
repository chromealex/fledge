<?php
// Downloads a URL N times with the curl extension and prints the bytes. Usage: php download.php URL N
$total = 0;
for ($i = 0; $i < intval($argv[2]); $i++) {
    $c = curl_init($argv[1]);
    curl_setopt($c, CURLOPT_RETURNTRANSFER, true);
    $total += strlen(curl_exec($c));
}
echo $total, "\n";
