use crate::error::DbError;
use sha2::{Digest, Sha256};

pub(super) const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 32;
const MIN_BLOB_LEN: usize = NONCE_LEN + TAG_LEN;

pub(super) fn fill_random(buf: &mut [u8]) -> Result<(), DbError> {
    getrandom::getrandom(buf)
        .map_err(|e| DbError::InvalidArgument(format!("system CSPRNG failed: {e}")))
}

pub(super) fn derive_master_key(file_key: &[u8; KEY_LEN]) -> [u8; KEY_LEN] {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    let mut h = Sha256::new();
    h.update(b"zbase-vault-v1:master");
    h.update(file_key);
    h.update([0u8]);
    h.update(user.as_bytes());
    h.update([0u8]);
    h.update(host.as_bytes());
    h.finalize().into()
}

fn derive_subkeys(master: &[u8; KEY_LEN]) -> ([u8; KEY_LEN], [u8; KEY_LEN]) {
    let mut enc_h = Sha256::new();
    enc_h.update(b"zbase-vault-v1:enc");
    enc_h.update(master);
    let k_enc: [u8; KEY_LEN] = enc_h.finalize().into();

    let mut mac_h = Sha256::new();
    mac_h.update(b"zbase-vault-v1:mac");
    mac_h.update(master);
    let k_mac: [u8; KEY_LEN] = mac_h.finalize().into();

    (k_enc, k_mac)
}

pub(super) fn encrypt_blob(
    master: &[u8; KEY_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<String, DbError> {
    let mut nonce = [0u8; NONCE_LEN];
    fill_random(&mut nonce)?;
    let (k_enc, k_mac) = derive_subkeys(master);
    let mut ciphertext = plaintext.to_vec();
    chacha20_apply(&k_enc, 1, &nonce, &mut ciphertext);
    let tag = compute_tag(&k_mac, aad, &nonce, &ciphertext);

    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len() + TAG_LEN);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    out.extend_from_slice(&tag);
    Ok(encode_hex(&out))
}

pub(super) fn decrypt_blob(
    master: &[u8; KEY_LEN],
    aad: &[u8],
    hex_blob: &str,
) -> Result<Vec<u8>, DbError> {
    let raw = decode_hex(hex_blob.trim())?;
    if raw.len() < MIN_BLOB_LEN {
        return Err(DbError::InvalidArgument("corrupt vault entry".into()));
    }
    let ct_end = raw.len() - TAG_LEN;
    let (nonce_slice, rest) = raw.split_at(NONCE_LEN);
    let (ciphertext, tag_slice) = rest.split_at(ct_end - NONCE_LEN);

    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(nonce_slice);
    let mut expected_tag = [0u8; TAG_LEN];
    expected_tag.copy_from_slice(tag_slice);

    let (k_enc, k_mac) = derive_subkeys(master);
    let actual_tag = compute_tag(&k_mac, aad, &nonce, ciphertext);
    if !ct_eq(&actual_tag, &expected_tag) {
        return Err(DbError::InvalidArgument(
            "vault authentication tag mismatch".into(),
        ));
    }

    let mut plaintext = ciphertext.to_vec();
    chacha20_apply(&k_enc, 1, &nonce, &mut plaintext);
    Ok(plaintext)
}

fn compute_tag(
    k_mac: &[u8; KEY_LEN],
    aad: &[u8],
    nonce: &[u8; NONCE_LEN],
    ciphertext: &[u8],
) -> [u8; TAG_LEN] {
    let aad_len = u32::try_from(aad.len()).unwrap_or(u32::MAX).to_be_bytes();
    let mut msg = Vec::with_capacity(2 + 4 + aad.len() + NONCE_LEN + ciphertext.len());
    msg.extend_from_slice(b"v1");
    msg.extend_from_slice(&aad_len);
    msg.extend_from_slice(aad);
    msg.extend_from_slice(nonce);
    msg.extend_from_slice(ciphertext);
    hmac_sha256(k_mac, &msg)
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_pad = [0u8; 64];
    if key.len() > 64 {
        let digest: [u8; 32] = Sha256::digest(key).into();
        k_pad[..32].copy_from_slice(&digest);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_pad[i];
        opad[i] ^= k_pad[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash: [u8; 32] = inner.finalize().into();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

fn ct_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn chacha20_apply(key: &[u8; 32], initial_counter: u32, nonce: &[u8; 12], data: &mut [u8]) {
    let mut counter = initial_counter;
    for chunk in data.chunks_mut(64) {
        let block = chacha20_block(key, counter, nonce);
        for (dst, src) in chunk.iter_mut().zip(block.iter()) {
            *dst ^= *src;
        }
        counter = counter.wrapping_add(1);
    }
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut state = [
        0x6170_7865,
        0x3320_646e,
        0x7962_2d32,
        0x6b20_6574,
        read_le_u32(&key[0..4]),
        read_le_u32(&key[4..8]),
        read_le_u32(&key[8..12]),
        read_le_u32(&key[12..16]),
        read_le_u32(&key[16..20]),
        read_le_u32(&key[20..24]),
        read_le_u32(&key[24..28]),
        read_le_u32(&key[28..32]),
        counter,
        read_le_u32(&nonce[0..4]),
        read_le_u32(&nonce[4..8]),
        read_le_u32(&nonce[8..12]),
    ];
    let initial = state;
    for _ in 0..10 {
        quarter_round(&mut state, 0, 4, 8, 12);
        quarter_round(&mut state, 1, 5, 9, 13);
        quarter_round(&mut state, 2, 6, 10, 14);
        quarter_round(&mut state, 3, 7, 11, 15);
        quarter_round(&mut state, 0, 5, 10, 15);
        quarter_round(&mut state, 1, 6, 11, 12);
        quarter_round(&mut state, 2, 7, 8, 13);
        quarter_round(&mut state, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        let word = state[i].wrapping_add(initial[i]).to_le_bytes();
        out[i * 4..i * 4 + 4].copy_from_slice(&word);
    }
    out
}

#[inline]
fn quarter_round(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

#[inline]
fn read_le_u32(src: &[u8]) -> u32 {
    let mut b = [0u8; 4];
    b.copy_from_slice(src);
    u32::from_le_bytes(b)
}

pub(super) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub(super) fn decode_hex(s: &str) -> Result<Vec<u8>, DbError> {
    if !s.len().is_multiple_of(2) {
        return Err(DbError::InvalidArgument("invalid hex length".into()));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let (pairs, _) = s.as_bytes().as_chunks::<2>();
    for pair in pairs {
        let hi = hex_val(pair[0])?;
        let lo = hex_val(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_val(b: u8) -> Result<u8, DbError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(DbError::InvalidArgument("invalid hex character".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc8439_chacha20_vector_and_rfc4231_hmac_vector() {
        let key: [u8; 32] = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b,
            0x1c, 0x1d, 0x1e, 0x1f,
        ];
        let nonce: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        let mut buf = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.".to_vec();
        chacha20_apply(&key, 1, &nonce, &mut buf);
        let expected_ct = "6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0bf91b65c5524733ab8f593dabcd62b3571639d624e65152ab8f530c359f0861d807ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab77937365af90bbf74a35be6b40b8eedf2785e42874d";
        assert_eq!(encode_hex(&buf), expected_ct);

        let tag = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            encode_hex(&tag),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }
}
