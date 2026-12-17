<?php
// SHA-256 and BLAKE2b of 64 MB, four times; prints the hashes.
$data = file_get_contents($argv[1] . "/data.bin");
for ($i = 0; $i < 4; $i++) {
    $a = hash("sha256", $data);
    $b = bin2hex(sodium_crypto_generichash($data, "", 32));
}
echo "$a\n$b\n";
