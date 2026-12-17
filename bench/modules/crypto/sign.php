<?php
// Ed25519: 20,000 messages signed and verified, and each checked against a changed message.
$kp = sodium_crypto_sign_keypair();
$sk = sodium_crypto_sign_secretkey($kp);
$pk = sodium_crypto_sign_publickey($kp);
$good = 0;
for ($i = 0; $i < 20000; $i++) {
    $m = "message $i";
    $sig = sodium_crypto_sign_detached($m, $sk);
    if (sodium_crypto_sign_verify_detached($sig, $m, $pk) && !sodium_crypto_sign_verify_detached($sig, $m . ".", $pk)) $good++;
}
echo "$good\n";
