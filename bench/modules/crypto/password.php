<?php
// Argon2id (t=2, 64 MB) hashes of 8 passwords, each checked with the right and a wrong password.
$good = 0;
for ($i = 0; $i < 8; $i++) {
    $pw = "password number $i";
    $h = sodium_crypto_pwhash_str($pw, SODIUM_CRYPTO_PWHASH_OPSLIMIT_INTERACTIVE, SODIUM_CRYPTO_PWHASH_MEMLIMIT_INTERACTIVE);
    if (sodium_crypto_pwhash_str_verify($h, $pw) && !sodium_crypto_pwhash_str_verify($h, $pw . "!")) $good++;
}
echo "$good\n";
