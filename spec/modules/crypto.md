# crypto: hashes, passwords, tokens, signatures, encryption

`use crypto`. Everything comes from libsodium; nothing here is new cryptography. Calls that can fail return `T!`.
Data and keys are `str`, which may hold any byte. Hashes come as lower-case hex.

| Call | Result |
|---|---|
| `crypto.sha256(data)`, `crypto.sha512(data)` | SHA-2 hash, hex |
| `crypto.blake2b(data)` | BLAKE2b with 32 bytes of output, hex |
| `crypto.hmac_sha256(key, data)`, `crypto.hmac_sha512(key, data)` | HMAC, hex; any key length |
| `crypto.hash_password(password)` | `str!`: Argon2id hash with a random salt, as text `$argon2id$v=19$...`; store this |
| `crypto.verify_password(hash, password)` | bool |
| `crypto.token(n)` | n random bytes as URL-safe base64, no padding: session ids |
| `crypto.random_bytes(n)` | n random bytes |
| `crypto.equal(a, b)` | bool in constant time: compare tokens and MACs with it |
| `crypto.sign_keys()` | a new `crypto.KeyPair { public, secret }` for Ed25519 (32 and 64 bytes) |
| `crypto.sign(secret, message)` | `str!`: 64-byte Ed25519 signature |
| `crypto.verify(public, message, signature)` | bool |
| `crypto.key()` | a new random 32-byte key for `encrypt` |
| `crypto.encrypt(key, data)` | `str!`: XChaCha20-Poly1305 with a random nonce: nonce (24 bytes), then data and tag (16 bytes) |
| `crypto.decrypt(key, box)` | `str!`: the data again; an error if the key is wrong or box was changed |

- Hash passwords only with `hash_password`, never with `sha256`. It takes about 0.1 s and 64 MB on purpose.
- Keep keys out of the source: read them from a file or the environment.
- Errors start with `crypto:`: a key of the wrong length, a box that was changed.

```
use crypto

fn main() {
    let h = crypto.hash_password("hunter2")?
    print(crypto.verify_password(h, "hunter2"))     // true
    let k = crypto.key()
    print(crypto.decrypt(k, crypto.encrypt(k, "secret note")?)?)
    let me = crypto.sign_keys()
    let sig = crypto.sign(me.secret, "hello")?
    print(crypto.verify(me.public, "hello", sig))   // true
    print(crypto.sha256("abc"))                     // ba7816bf...
}
```

Needs libsodium: macOS `brew install libsodium`, Linux `apt install libsodium-dev`.
