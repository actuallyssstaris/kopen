// RFC 6238 codes: 6 digits, 30 second steps, SHA-1. What every authenticator app speaks.

use hmac::{Hmac, Mac};
use sha1::Sha1;

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn new_secret() -> String {
    base32(&super::random_bytes(20))
}

pub fn base32(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(5) {
        let mut buf = [0u8; 5];
        buf[..chunk.len()].copy_from_slice(chunk);
        let bits = u64::from_be_bytes([0, 0, 0, buf[0], buf[1], buf[2], buf[3], buf[4]]);
        let chars = (chunk.len() * 8).div_ceil(5);
        for i in 0..chars {
            out.push(ALPHABET[((bits >> (35 - i * 5)) & 31) as usize] as char);
        }
    }
    out
}

fn unbase32(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0);
    for c in text.chars().filter(|c| !matches!(c, ' ' | '=')) {
        let value = ALPHABET.iter().position(|a| *a as char == c.to_ascii_uppercase())? as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn code_at(key: &[u8], step: u64) -> u32 {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("hmac takes any key");
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let at = (digest[19] & 0x0f) as usize;
    let number = u32::from_be_bytes([digest[at] & 0x7f, digest[at + 1], digest[at + 2], digest[at + 3]]);
    number % 1_000_000
}

/// Accepts the code for now, or one step either side for clock drift.
pub fn check(secret: &str, code: &str, time: u64) -> bool {
    let code = code.trim().replace(' ', "");
    let (Some(key), Ok(wanted)) = (unbase32(secret), code.parse::<u32>()) else {
        return false;
    };
    if code.len() != 6 {
        return false;
    }
    let step = time / 30;
    [step.saturating_sub(1), step, step + 1]
        .iter()
        .fold(false, |hit, s| hit | (code_at(&key, *s) == wanted))
}

pub fn uri(secret: &str, username: &str) -> String {
    format!("otpauth://totp/kOpen:{username}?secret={secret}&issuer=kOpen&digits=6&period=30")
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 6238 test key "12345678901234567890", time 59 -> 94287082 (8 digits), 6 digits 287082.
    #[test]
    fn rfc_vector() {
        let secret = base32(b"12345678901234567890");
        assert_eq!(secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert!(check(&secret, "287082", 59));
        assert!(!check(&secret, "287083", 59));
    }

    #[test]
    fn round_trip() {
        let bytes = [1u8, 2, 3, 250, 99, 7, 8];
        assert_eq!(unbase32(&base32(&bytes)).unwrap(), bytes);
    }
}
