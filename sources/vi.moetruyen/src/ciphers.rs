use aes::cipher::{BlockDecryptMut, KeyIvInit as CbcKeyIvInit, block_padding::Pkcs7};
use aes_gcm_siv::Aes256GcmSiv;
use aes_siv::siv::Aes256Siv;
use aidoku::alloc::{String, Vec, string::ToString, vec};
use chacha20::{
	ChaCha20,
	cipher::{StreamCipher, StreamCipherSeek},
	hchacha,
};
use chacha20poly1305::{
	ChaCha20Poly1305 as RustChaCha20Poly1305, XChaCha20Poly1305 as RustXChaCha20Poly1305,
	aead::{Aead, KeyInit, Payload},
};
use core::cmp::min;
use crypto_secretbox::XSalsa20Poly1305 as RustXSalsa20Poly1305;
use hmac::{Hmac, Mac};
use poly1305::Poly1305;
use sha2::{Digest, Sha256, Sha512};
use subtle::ConstantTimeEq;
use zeroize::Zeroize;

type HmacSha512 = Hmac<Sha512>;
type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;
const TAG_LEN: usize = 32;

// https://github.com/keiyoushi/extensions-source/tree/main/lib/aessiv/src/keiyoushi/lib/aessiv
// ============================================================================
// p02: ChaCha20-Poly1305 (RFC 8439)
// ============================================================================

pub fn p02_decrypt(
	key: &[u8],
	nonce: &[u8],
	ciphertext: &[u8],
	aad: &[u8],
) -> Result<Vec<u8>, String> {
	if key.len() != 32 {
		return Err("ChaCha20-Poly1305 key must be 32 bytes".into());
	}
	if nonce.len() != 12 {
		return Err("ChaCha20-Poly1305 nonce must be 12 bytes".into());
	}
	if ciphertext.len() < 16 {
		return Err("ChaCha20-Poly1305 ciphertext too short".into());
	}
	let cipher = RustChaCha20Poly1305::new_from_slice(key)
		.map_err(|_| "Invalid ChaCha20-Poly1305 key".to_string())?;
	cipher
		.decrypt(
			nonce.into(),
			Payload {
				msg: ciphertext,
				aad,
			},
		)
		.map_err(|_| "ChaCha20-Poly1305 authentication failed".into())
}

// ============================================================================
// p03: XChaCha20-Poly1305
// ============================================================================

pub fn p03_decrypt(
	key: &[u8],
	nonce: &[u8],
	ciphertext: &[u8],
	aad: &[u8],
) -> Result<Vec<u8>, String> {
	if key.len() != 32 {
		return Err("XChaCha20-Poly1305 key must be 32 bytes".into());
	}
	if nonce.len() != 24 {
		return Err("XChaCha20-Poly1305 nonce must be 24 bytes".into());
	}
	let cipher = RustXChaCha20Poly1305::new_from_slice(key)
		.map_err(|_| "Invalid XChaCha20-Poly1305 key".to_string())?;
	cipher
		.decrypt(
			nonce.into(),
			Payload {
				msg: ciphertext,
				aad,
			},
		)
		.map_err(|_| "XChaCha20-Poly1305 authentication failed".into())
}

// ============================================================================
// p04: NaCl XSalsa20-Poly1305 secretbox
// ============================================================================

pub fn p04_decrypt(key: &[u8], body: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
	if key.len() != 32 {
		return Err("XSalsa20-Poly1305 key must be 32 bytes".into());
	}
	if body.len() <= 48 {
		return Err("IMGX p04 payload too short".into());
	}

	let cipher = RustXSalsa20Poly1305::new_from_slice(key)
		.map_err(|_| "Invalid XSalsa20-Poly1305 key".to_string())?;
	let mut plain = cipher
		.decrypt((&body[0..24]).into(), &body[24..])
		.map_err(|_| "secretbox authentication failed".to_string())?;

	if plain.len() < 32 {
		plain.zeroize();
		return Err("IMGX p04 plaintext too short".into());
	}

	let expected_hash = Sha256::digest(aad);
	if !bool::from(plain[0..32].ct_eq(expected_hash.as_slice())) {
		plain.zeroize();
		return Err("IMGX v4 context authentication failed".into());
	}

	Ok(plain.split_off(32))
}

// ============================================================================
// p05: XChaCha20-Poly1305 secretstream
// ============================================================================

const P05_STREAM_CHUNK: usize = 262_144;

pub fn p05_decrypt_stream(
	key: &[u8],
	body: &[u8],
	aad: &[u8],
	plain_bytes: usize,
) -> Result<Vec<u8>, String> {
	if key.len() != 32 {
		return Err("IMGX p05 key must be 32 bytes".into());
	}
	if body.len() < 24 {
		return Err("IMGX p05 stream header truncated".into());
	}

	let key_array: [u8; 32] = key
		.try_into()
		.map_err(|_| "IMGX p05 key must be 32 bytes".to_string())?;
	let header_nonce: [u8; 16] = body[..16]
		.try_into()
		.map_err(|_| "IMGX p05 stream header truncated".to_string())?;
	let subkey = hchacha::<chacha20::cipher::consts::U10>(&key_array.into(), &header_nonce.into());
	let mut stream_key = [0u8; 32];
	stream_key.copy_from_slice(&subkey);
	let mut inner_nonce: [u8; 8] = body[16..24]
		.try_into()
		.map_err(|_| "IMGX p05 stream header truncated".to_string())?;
	let mut output = vec![0u8; plain_bytes];
	let mut mac_input = Vec::with_capacity(
		aad.len()
			.saturating_add(P05_STREAM_CHUNK)
			.saturating_add(110),
	);
	let mut counter = 1u32;
	let mut offset = 24usize;

	let result = (|| -> Result<(), String> {
		let mut written = 0usize;
		while written < plain_bytes {
			let size = min(P05_STREAM_CHUNK, plain_bytes - written);
			let frame_len = size
				.checked_add(17)
				.ok_or_else(|| "IMGX p05 stream length overflow".to_string())?;
			let end = offset
				.checked_add(frame_len)
				.ok_or_else(|| "IMGX p05 stream length overflow".to_string())?;
			let input = body
				.get(offset..end)
				.ok_or_else(|| "IMGX stream truncated".to_string())?;

			let mut nonce = [0u8; 12];
			nonce[..4].copy_from_slice(&counter.to_le_bytes());
			nonce[4..].copy_from_slice(&inner_nonce);

			let mut stream_cipher = ChaCha20::new((&stream_key).into(), (&nonce).into());
			let mut poly_key_block = [0u8; 64];
			stream_cipher.apply_keystream(&mut poly_key_block);
			let mut poly_key = [0u8; 32];
			poly_key.copy_from_slice(&poly_key_block[..32]);
			poly_key_block.zeroize();

			let mut auth_block = [0u8; 64];
			auth_block[0] = input[0];
			stream_cipher.seek(64);
			stream_cipher.apply_keystream(&mut auth_block);
			let tag = auth_block[0];
			auth_block[0] = input[0];

			let ciphertext = &input[1..size + 1];
			let stored = &input[size + 1..];
			mac_input.clear();
			mac_input.extend_from_slice(aad);
			mac_input.resize(mac_input.len() + (16 - aad.len() % 16) % 16, 0);
			mac_input.extend_from_slice(&auth_block);
			mac_input.extend_from_slice(ciphertext);
			mac_input.resize(mac_input.len() + size % 16, 0);
			mac_input.extend_from_slice(&(aad.len() as u64).to_le_bytes());
			mac_input.extend_from_slice(&((64 + size) as u64).to_le_bytes());
			let mac = Poly1305::new((&poly_key).into()).compute_unpadded(&mac_input);
			poly_key.zeroize();
			auth_block.zeroize();
			mac_input.zeroize();

			if stored.len() != 16 || !bool::from(mac.as_slice().ct_eq(stored)) {
				return Err("IMGX authentication failed".into());
			}

			let expected_tag = if written + size == plain_bytes { 3 } else { 0 };
			if tag != expected_tag {
				return Err("IMGX stream tag invalid".into());
			}

			let message = &mut output[written..written + size];
			message.copy_from_slice(ciphertext);
			stream_cipher.seek(128);
			stream_cipher.apply_keystream(message);

			for i in 0..8 {
				inner_nonce[i] ^= stored[i];
			}
			counter = counter.wrapping_add(1);
			if tag & 2 != 0 || counter == 0 {
				let mut material = [0u8; 40];
				material[..32].copy_from_slice(&stream_key);
				material[32..].copy_from_slice(&inner_nonce);

				let mut rekey_nonce = [0u8; 12];
				rekey_nonce[..4].copy_from_slice(&counter.to_le_bytes());
				rekey_nonce[4..].copy_from_slice(&inner_nonce);
				ChaCha20::new((&stream_key).into(), (&rekey_nonce).into())
					.apply_keystream(&mut material);

				stream_key.zeroize();
				stream_key.copy_from_slice(&material[..32]);
				inner_nonce.copy_from_slice(&material[32..]);
				material.zeroize();
				counter = 1;
			}

			offset = end;
			written += size;
		}

		if offset != body.len() {
			return Err("IMGX stream trailing bytes".into());
		}
		Ok(())
	})();

	stream_key.zeroize();
	inner_nonce.zeroize();
	if let Err(error) = result {
		output.zeroize();
		return Err(error);
	}

	Ok(output)
}

// ============================================================================
// p06: AES-256-CBC + HMAC-SHA512 (ported from AesCbcHmac.kt)
// ============================================================================

/// Body: `iv(16) || ciphertext || mac(32)`
/// MAC = `HMAC-SHA512(macKey, aad || iv || ct || be64(aad.len() * 8)).take(32)`
pub fn p06_decrypt(key: &[u8], body: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
	if key.len() != 64 {
		return Err("IMGX p06 key must be 64 bytes".into());
	}
	if body.len() <= 48 {
		return Err("IMGX p06 payload too short".into());
	}

	let iv = &body[0..16];
	let ct = &body[16..body.len() - 32];
	let mac = &body[body.len() - 32..];

	let mut mac_key = [0u8; 32];
	let mut enc_key = [0u8; 32];
	mac_key.copy_from_slice(&key[0..32]);
	enc_key.copy_from_slice(&key[32..64]);

	let res = (|| -> Result<Vec<u8>, String> {
		let len_block = ((aad.len() as u64) * 8).to_be_bytes();

		let mut mac_instance = <HmacSha512 as Mac>::new_from_slice(&mac_key)
			.map_err(|_| "Invalid HMAC-SHA512 key".to_string())?;
		mac_instance.update(aad);
		mac_instance.update(iv);
		mac_instance.update(ct);
		mac_instance.update(&len_block);
		let digest = mac_instance.finalize().into_bytes();

		if !bool::from(mac.ct_eq(&digest[0..32])) {
			return Err("IMGX p06 authentication failed".into());
		}

		let mut buf = ct.to_vec();
		let plain = Aes256CbcDec::new(&enc_key.into(), iv.into())
			.decrypt_padded_mut::<Pkcs7>(&mut buf)
			.map_err(|_| "IMGX p06 AES-CBC decryption failed".to_string())?;
		Ok(plain.to_vec())
	})();

	mac_key.zeroize();
	enc_key.zeroize();
	res
}

// ============================================================================
// p07: AES-256-GCM-SIV
// ============================================================================

pub fn p07_decrypt(
	key: &[u8],
	nonce: &[u8],
	ciphertext: &[u8],
	aad: &[u8],
) -> Result<Vec<u8>, String> {
	if key.len() != 32 {
		return Err("AES-GCM-SIV key must be 32 bytes".into());
	}
	if nonce.len() != 12 {
		return Err("AES-GCM-SIV nonce must be 12 bytes".into());
	}
	let cipher =
		Aes256GcmSiv::new_from_slice(key).map_err(|_| "Invalid AES-GCM-SIV key".to_string())?;
	cipher
		.decrypt(
			nonce.into(),
			aes_gcm_siv::aead::Payload {
				msg: ciphertext,
				aad,
			},
		)
		.map_err(|_| "AES-GCM-SIV authentication failed".into())
}

// ============================================================================
// p08: AES-SIV (RFC 5297, 64-byte key, body = tag(16) || ct)
// ============================================================================

pub fn p08_decrypt(key: &[u8], body: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
	if key.len() != 64 {
		return Err("AES-SIV key must be 64 bytes".into());
	}
	if body.len() < 16 {
		return Err("AES-SIV payload too short".into());
	}
	let mut cipher =
		Aes256Siv::new_from_slice(key).map_err(|_| "Invalid AES-SIV key".to_string())?;
	cipher
		.decrypt([aad], body)
		.map_err(|_| "AES-SIV authentication failed".into())
}

// ============================================================================
// Shared AES Round & Constants for AEGIS-256 and AEGIS-128L
// ============================================================================

const AES_SBOX: [u8; 256] = [
	0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
	0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
	0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
	0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
	0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
	0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
	0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
	0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
	0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
	0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
	0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
	0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
	0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
	0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
	0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
	0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

const AEGIS_C0: [u8; 16] = [
	0x00, 0x01, 0x01, 0x02, 0x03, 0x05, 0x08, 0x0d, 0x15, 0x22, 0x37, 0x59, 0x90, 0xe9, 0x79, 0x62,
];

const AEGIS_C1: [u8; 16] = [
	0xdb, 0x3d, 0x18, 0x55, 0x6d, 0xc2, 0x2f, 0xf1, 0x20, 0x11, 0x31, 0x42, 0x73, 0xb5, 0x28, 0xdd,
];

#[inline]
fn xtime(a: u8) -> u8 {
	let shl = a << 1;
	let mask = if (a >> 7) & 1 != 0 { 0x1b } else { 0x00 };
	shl ^ mask
}

#[inline]
fn xor16(a: &[u8; 16], b: &[u8; 16]) -> [u8; 16] {
	let mut out = [0u8; 16];
	for i in 0..16 {
		out[i] = a[i] ^ b[i];
	}
	out
}

#[inline]
fn and16(a: &[u8; 16], b: &[u8; 16]) -> [u8; 16] {
	let mut out = [0u8; 16];
	for i in 0..16 {
		out[i] = a[i] & b[i];
	}
	out
}

/// AESRound(input, round_key) = SubBytes + ShiftRows + MixColumns + AddRoundKey
fn aes_round(input: &[u8; 16], round_key: &[u8; 16]) -> [u8; 16] {
	let mut s = [0u8; 16];
	for i in 0..16 {
		s[i] = AES_SBOX[input[i] as usize];
	}

	let mut sr = [0u8; 16];
	sr[0] = s[0];
	sr[4] = s[4];
	sr[8] = s[8];
	sr[12] = s[12];
	sr[1] = s[5];
	sr[5] = s[9];
	sr[9] = s[13];
	sr[13] = s[1];
	sr[2] = s[10];
	sr[6] = s[14];
	sr[10] = s[2];
	sr[14] = s[6];
	sr[3] = s[15];
	sr[7] = s[3];
	sr[11] = s[7];
	sr[15] = s[11];

	let mut out = [0u8; 16];
	for c in 0..4 {
		let i = c * 4;
		let a0 = sr[i];
		let a1 = sr[i + 1];
		let a2 = sr[i + 2];
		let a3 = sr[i + 3];
		out[i] = xtime(a0) ^ xtime(a1) ^ a1 ^ a2 ^ a3;
		out[i + 1] = a0 ^ xtime(a1) ^ xtime(a2) ^ a2 ^ a3;
		out[i + 2] = a0 ^ a1 ^ xtime(a2) ^ xtime(a3) ^ a3;
		out[i + 3] = xtime(a0) ^ a0 ^ a1 ^ a2 ^ xtime(a3);
	}

	for i in 0..16 {
		out[i] ^= round_key[i];
	}
	out
}

// ============================================================================
// p09: AEGIS-256 (32-byte tag)
// ============================================================================

fn a256_update(s: &mut [[u8; 16]; 6], m: &[u8; 16]) {
	let s0 = aes_round(&s[5], &xor16(&s[0], m));
	let s1 = aes_round(&s[0], &s[1]);
	let s2 = aes_round(&s[1], &s[2]);
	let s3 = aes_round(&s[2], &s[3]);
	let s4 = aes_round(&s[3], &s[4]);
	let s5 = aes_round(&s[4], &s[5]);
	*s = [s0, s1, s2, s3, s4, s5];
}

fn a256_init(key: &[u8; 32], nonce: &[u8; 32]) -> [[u8; 16]; 6] {
	let mut k0 = [0u8; 16];
	let mut k1 = [0u8; 16];
	let mut n0 = [0u8; 16];
	let mut n1 = [0u8; 16];
	k0.copy_from_slice(&key[0..16]);
	k1.copy_from_slice(&key[16..32]);
	n0.copy_from_slice(&nonce[0..16]);
	n1.copy_from_slice(&nonce[16..32]);

	let k0n0 = xor16(&k0, &n0);
	let k1n1 = xor16(&k1, &n1);

	let mut s = [
		k0n0,
		k1n1,
		AEGIS_C1,
		AEGIS_C0,
		xor16(&k0, &AEGIS_C0),
		xor16(&k1, &AEGIS_C1),
	];

	for _ in 0..4 {
		a256_update(&mut s, &k0);
		a256_update(&mut s, &k1);
		a256_update(&mut s, &k0n0);
		a256_update(&mut s, &k1n1);
	}
	s
}

fn a256_dec(s: &mut [[u8; 16]; 6], ci: &[u8; 16]) -> [u8; 16] {
	let z = xor16(&xor16(&xor16(&s[1], &s[4]), &s[5]), &and16(&s[2], &s[3]));
	let xi = xor16(ci, &z);
	a256_update(s, &xi);
	xi
}

fn a256_finalize(s: &mut [[u8; 16]; 6], ad_len_bits: u64, msg_len_bits: u64) -> [u8; 32] {
	let mut len_buf = [0u8; 16];
	len_buf[0..8].copy_from_slice(&ad_len_bits.to_le_bytes());
	len_buf[8..16].copy_from_slice(&msg_len_bits.to_le_bytes());

	let t = xor16(&s[3], &len_buf);
	for _ in 0..7 {
		a256_update(s, &t);
	}

	let mut tag = [0u8; 32];
	let t0 = xor16(&xor16(&s[0], &s[1]), &s[2]);
	let t1 = xor16(&xor16(&s[3], &s[4]), &s[5]);
	tag[0..16].copy_from_slice(&t0);
	tag[16..32].copy_from_slice(&t1);
	tag
}

pub fn p09_decrypt(
	key: &[u8],
	nonce: &[u8],
	ciphertext: &[u8],
	aad: &[u8],
) -> Result<Vec<u8>, String> {
	if key.len() != 32 {
		return Err("AEGIS-256 key must be 32 bytes".into());
	}
	if nonce.len() != 32 {
		return Err("AEGIS-256 nonce must be 32 bytes".into());
	}
	if ciphertext.len() < TAG_LEN {
		return Err("AEGIS-256 ciphertext too short".into());
	}

	let key_arr: [u8; 32] = key.try_into().unwrap();
	let nonce_arr: [u8; 32] = nonce.try_into().unwrap();
	let mut s = a256_init(&key_arr, &nonce_arr);

	let mut off = 0usize;
	while off < aad.len() {
		let mut block = [0u8; 16];
		let end = min(off + 16, aad.len());
		block[0..(end - off)].copy_from_slice(&aad[off..end]);
		a256_update(&mut s, &block);
		off += 16;
	}

	let msg_len = ciphertext.len() - TAG_LEN;
	let mut msg = vec![0u8; msg_len];

	let mut i = 0usize;
	while i + 16 <= msg_len {
		let ci: [u8; 16] = ciphertext[i..i + 16].try_into().unwrap();
		let xi = a256_dec(&mut s, &ci);
		msg[i..i + 16].copy_from_slice(&xi);
		i += 16;
	}

	let rem = msg_len % 16;
	if rem > 0 {
		let o = msg_len - rem;
		let z = xor16(&xor16(&xor16(&s[1], &s[4]), &s[5]), &and16(&s[2], &s[3]));
		let mut padded = [0u8; 16];
		padded[0..rem].copy_from_slice(&ciphertext[o..msg_len]);
		let out = xor16(&padded, &z);
		msg[o..msg_len].copy_from_slice(&out[0..rem]);

		let mut v = [0u8; 16];
		v[0..rem].copy_from_slice(&msg[o..msg_len]);
		a256_update(&mut s, &v);
	}

	let expected = a256_finalize(&mut s, (aad.len() as u64) * 8, (msg_len as u64) * 8);
	let provided = &ciphertext[msg_len..msg_len + TAG_LEN];
	if !bool::from(expected.ct_eq(provided)) {
		return Err("AEGIS-256 authentication failed".into());
	}
	Ok(msg)
}

// ============================================================================
// p10: AEGIS-128L (32-byte tag)
// ============================================================================

fn a128l_update(s: &mut [[u8; 16]; 8], m0: &[u8; 16], m1: &[u8; 16]) {
	let sp = [
		aes_round(&s[7], &xor16(&s[0], m0)),
		aes_round(&s[0], &s[1]),
		aes_round(&s[1], &s[2]),
		aes_round(&s[2], &s[3]),
		aes_round(&s[3], &xor16(&s[4], m1)),
		aes_round(&s[4], &s[5]),
		aes_round(&s[5], &s[6]),
		aes_round(&s[6], &s[7]),
	];
	*s = sp;
}

fn a128l_init(key: &[u8; 16], nonce: &[u8; 16]) -> [[u8; 16]; 8] {
	let kn = xor16(key, nonce);
	let mut s = [
		kn,
		AEGIS_C1,
		AEGIS_C0,
		AEGIS_C1,
		kn,
		xor16(key, &AEGIS_C0),
		xor16(key, &AEGIS_C1),
		xor16(key, &AEGIS_C0),
	];
	for _ in 0..10 {
		a128l_update(&mut s, nonce, key);
	}
	s
}

fn a128l_dec(s: &mut [[u8; 16]; 8], ci: &[u8; 32]) -> [u8; 32] {
	let z0 = xor16(&xor16(&s[1], &s[6]), &and16(&s[2], &s[3]));
	let z1 = xor16(&xor16(&s[2], &s[5]), &and16(&s[6], &s[7]));
	let t0: [u8; 16] = ci[0..16].try_into().unwrap();
	let t1: [u8; 16] = ci[16..32].try_into().unwrap();
	let out0 = xor16(&t0, &z0);
	let out1 = xor16(&t1, &z1);
	a128l_update(s, &out0, &out1);

	let mut combined = [0u8; 32];
	combined[0..16].copy_from_slice(&out0);
	combined[16..32].copy_from_slice(&out1);
	combined
}

fn a128l_finalize(
	s: &mut [[u8; 16]; 8],
	ad_len_bits: u64,
	msg_len_bits: u64,
	tag_len: usize,
) -> Vec<u8> {
	let mut lb = [0u8; 16];
	lb[0..8].copy_from_slice(&ad_len_bits.to_le_bytes());
	lb[8..16].copy_from_slice(&msg_len_bits.to_le_bytes());

	let t = xor16(&s[2], &lb);
	for _ in 0..7 {
		a128l_update(s, &t, &t);
	}

	if tag_len == 32 {
		let mut t0 = [0u8; 16];
		let mut t1 = [0u8; 16];
		for i in 0..4 {
			for j in 0..16 {
				t0[j] ^= s[i][j];
				t1[j] ^= s[i + 4][j];
			}
		}
		let mut tag = vec![0u8; 32];
		tag[0..16].copy_from_slice(&t0);
		tag[16..32].copy_from_slice(&t1);
		tag
	} else {
		let mut tag = [0u8; 16];
		for state in s.iter().take(7) {
			for (tag_byte, state_byte) in tag.iter_mut().zip(state) {
				*tag_byte ^= state_byte;
			}
		}
		tag.to_vec()
	}
}

pub fn p10_decrypt(
	key: &[u8],
	nonce: &[u8],
	ciphertext: &[u8],
	aad: &[u8],
) -> Result<Vec<u8>, String> {
	if key.len() != 16 {
		return Err("AEGIS-128L key must be 16 bytes".into());
	}
	if nonce.len() != 16 {
		return Err("AEGIS-128L nonce must be 16 bytes".into());
	}
	if ciphertext.len() < TAG_LEN {
		return Err("AEGIS-128L ciphertext too short".into());
	}

	let key_arr: [u8; 16] = key.try_into().unwrap();
	let nonce_arr: [u8; 16] = nonce.try_into().unwrap();
	let mut s = a128l_init(&key_arr, &nonce_arr);

	let mut off = 0usize;
	while off < aad.len() {
		let mut b0 = [0u8; 16];
		let mut b1 = [0u8; 16];
		let end0 = min(off + 16, aad.len());
		b0[0..(end0 - off)].copy_from_slice(&aad[off..end0]);
		if off + 16 < aad.len() {
			let end1 = min(off + 32, aad.len());
			b1[0..(end1 - (off + 16))].copy_from_slice(&aad[(off + 16)..end1]);
		}
		a128l_update(&mut s, &b0, &b1);
		off += 32;
	}

	let msg_len = ciphertext.len() - TAG_LEN;
	let mut msg = vec![0u8; msg_len];

	let mut i = 0usize;
	while i + 32 <= msg_len {
		let ci: [u8; 32] = ciphertext[i..i + 32].try_into().unwrap();
		let xi = a128l_dec(&mut s, &ci);
		msg[i..i + 32].copy_from_slice(&xi);
		i += 32;
	}

	let rem = msg_len % 32;
	if rem > 0 {
		let o = msg_len - rem;
		let z0 = xor16(&xor16(&s[1], &s[6]), &and16(&s[2], &s[3]));
		let z1 = xor16(&xor16(&s[2], &s[5]), &and16(&s[6], &s[7]));
		let mut padded = [0u8; 32];
		padded[0..rem].copy_from_slice(&ciphertext[o..msg_len]);
		let p0: [u8; 16] = padded[0..16].try_into().unwrap();
		let p1: [u8; 16] = padded[16..32].try_into().unwrap();
		let out0 = xor16(&p0, &z0);
		let out1 = xor16(&p1, &z1);

		let mut combined = [0u8; 32];
		combined[0..16].copy_from_slice(&out0);
		combined[16..32].copy_from_slice(&out1);
		msg[o..msg_len].copy_from_slice(&combined[0..rem]);

		let mut v = [0u8; 32];
		v[0..rem].copy_from_slice(&msg[o..msg_len]);
		let v0: [u8; 16] = v[0..16].try_into().unwrap();
		let v1: [u8; 16] = v[16..32].try_into().unwrap();
		a128l_update(&mut s, &v0, &v1);
	}

	let expected = a128l_finalize(
		&mut s,
		(aad.len() as u64) * 8,
		(msg_len as u64) * 8,
		TAG_LEN,
	);
	let provided = &ciphertext[msg_len..msg_len + TAG_LEN];
	if !bool::from(expected.ct_eq(provided)) {
		return Err("AEGIS-128L authentication failed".into());
	}
	Ok(msg)
}
