// Argon2id (t=2, 64 MB) hashes of 8 passwords, each checked with the right and a wrong password.
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};

fn main() {
    let a = Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(65536, 2, 1, None).unwrap());
    let mut good = 0;
    for i in 0..8 {
        let pw = format!("password number {i}");
        let salt = SaltString::generate(&mut OsRng);
        let h = a.hash_password(pw.as_bytes(), &salt).unwrap().to_string();
        let p = PasswordHash::new(&h).unwrap();
        if a.verify_password(pw.as_bytes(), &p).is_ok() && a.verify_password(format!("{pw}!").as_bytes(), &p).is_err() {
            good += 1;
        }
    }
    println!("{good}");
}
