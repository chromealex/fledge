<?php
// XChaCha20-Poly1305: 64 MB encrypted and decrypted in pieces of 1 MB; prints the bytes that came back.
$data = file_get_contents($argv[1] . "/data.bin");
$key = sodium_crypto_aead_xchacha20poly1305_ietf_keygen();
$back = 0;
for ($at = 0; $at < strlen($data); $at += 1 << 20) {
    $part = substr($data, $at, 1 << 20);
    $nonce = random_bytes(24);
    $box = $nonce . sodium_crypto_aead_xchacha20poly1305_ietf_encrypt($part, "", $nonce, $key);
    $got = sodium_crypto_aead_xchacha20poly1305_ietf_decrypt(substr($box, 24), "", substr($box, 0, 24), $key);
    if ($got === $part) $back += strlen($part);
}
echo "$back\n";
