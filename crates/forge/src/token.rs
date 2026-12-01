//! Random tokens, shared by `deploy` and the OAuth shim.
//!
//! All tokens are random hex. The bearer token is 32 random bytes
//! (64 hex chars); OAuth codes and client ids are shorter random hex
//! strings with a prefix.

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

/// A bearer token: 32 random bytes, hex-encoded (64 chars).
pub fn generate_token() -> String {
    hex_encode(&random_bytes(32))
}

/// `n` random bytes, hex-encoded.
pub fn random_hex(n: usize) -> String {
    hex_encode(&random_bytes(n))
}

fn random_bytes(n: usize) -> Vec<u8> {
    use std::io::Read;
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        let mut bytes = vec![0u8; n];
        if f.read_exact(&mut bytes).is_ok() {
            return bytes;
        }
    }
    // Fallback (non-Unix): mix time, pid, and a counter through a xorshift.
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ ((std::process::id() as u64) << 32);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.push((seed >> 32) as u8);
    }
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_64_hex_chars_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 64, "{a}");
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn hex_encoding_is_lowercase_and_padded() {
        assert_eq!(hex_encode(&[0, 15, 255]), "000fff");
    }
}
