// Ed25519: 20,000 messages signed and verified, and each checked against a changed message.
use ed25519_dalek::{Signer, SigningKey, Verifier};

fn main() {
    let key = SigningKey::generate(&mut rand_core::OsRng);
    let public = key.verifying_key();
    let mut good = 0;
    for i in 0..20000 {
        let m = format!("message {i}");
        let sig = key.sign(m.as_bytes());
        if public.verify(m.as_bytes(), &sig).is_ok() && public.verify(format!("{m}.").as_bytes(), &sig).is_err() {
            good += 1;
        }
    }
    println!("{good}");
}
