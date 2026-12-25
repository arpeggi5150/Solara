//! Who wrote the package index. Its signature is `<index>.sig` beside it: base64 of an Ed25519
//! signature over the index's exact bytes, made by the ZeeCreations release pipeline.
//!
//! Solara changes plugins by itself only from a signed index. Without a signature the browser still
//! works by hand, with every checksum checked as before.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{ED25519, UnparsedPublicKey};

/// Public half of the ZeeCreations update key, the same in every ZeeCreations program.
pub const UPDATE_KEY: &str = "GlnE0Kh+l0hls9aY3DI+aO+t9yITL/1DMwbwc9hGJ10=";

/// Whether `signature` (base64) is `key`'s signature over `bytes`. Anything unreadable is a no.
pub fn is_signed(bytes: &[u8], signature: &str, key: &str) -> bool {
    let (Ok(key), Ok(sig)) = (STANDARD.decode(key.trim()), STANDARD.decode(signature.trim())) else { return false };
    UnparsedPublicKey::new(&ED25519, key).verify(bytes, &sig).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn accepts_only_the_exact_bytes_and_the_right_key() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = STANDARD.encode(pair.public_key().as_ref());
        let sig = STANDARD.encode(pair.sign(b"index").as_ref());
        assert!(is_signed(b"index", &format!("{sig}\n"), &key));
        assert!(!is_signed(b"index ", &sig, &key));
        assert!(!is_signed(b"index", &sig, UPDATE_KEY));
        assert!(!is_signed(b"index", "", &key));
        assert!(!is_signed(b"index", "not base64!", &key));
        assert_eq!(STANDARD.decode(UPDATE_KEY).unwrap().len(), 32);
    }
}
