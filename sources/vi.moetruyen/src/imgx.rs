use aes_gcm::{
	Aes256Gcm, Nonce,
	aead::{Aead, KeyInit, Payload},
};
use aidoku::{
	alloc::{
		Vec,
		collections::BTreeMap,
		format,
		string::{String, ToString},
		vec,
	},
	imports::{html::Document, net::Request},
};
use base64::{
	Engine,
	engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use hkdf::Hkdf;
use p256::{PublicKey, SecretKey, elliptic_curve::sec1::ToEncodedPoint};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use hmac::{Hmac, Mac};
use regex::Regex;
use serde::{Serialize, de::DeserializeOwned};

use crate::{
	ciphers::{
		p02_decrypt, p03_decrypt, p04_decrypt, p05_decrypt_stream, p06_decrypt, p07_decrypt,
		p08_decrypt, p09_decrypt, p10_decrypt,
	},
	helpers::decode_url_component,
	models::{
		BootstrapRequest, BootstrapResponse, ChannelKeys, DecryptedChannelKeys, ImgxGrant,
		ImgxPageAccess, PageAccessProof, PageAccessRequest, PageAccessResponse,
		ReaderBootstrapConfig, ReaderCapability, ReaderMediaEntry, SealedChannel,
	},
};

// https://github.com/keiyoushi/extensions-source/blob/main/lib-multisrc/bfang/src/eu/kanade/tachiyomi/multisrc/bfang/ImgxCrypto.kt
const GOLDEN: u64 = 2_654_435_769;

pub fn random_bytes(size: usize) -> Vec<u8> {
	let mut out = Vec::with_capacity(size);
	let mut seed = GOLDEN;
	while out.len() < size {
		seed = xorshift32(seed);
		let remaining = size - out.len();
		let chunk = [
			(seed & 0xff) as u8,
			((seed >> 8) & 0xff) as u8,
			((seed >> 16) & 0xff) as u8,
			((seed >> 24) & 0xff) as u8,
		];
		let chunk_len = remaining.min(chunk.len());
		out.extend_from_slice(&chunk[..chunk_len]);
	}

	out
}

pub fn base64_url_encode(bytes: &[u8]) -> String {
	URL_SAFE_NO_PAD.encode(bytes)
}

pub fn base64_url_decode(value: &str) -> Result<Vec<u8>, String> {
	if let Ok(decoded) = URL_SAFE_NO_PAD.decode(value) {
		return Ok(decoded);
	}
	let normalized = value.replace('-', "+").replace('_', "/");
	let pad_len = (4 - (normalized.len() % 4)) % 4;
	let padded = format!("{}{}", normalized, "=".repeat(pad_len));
	STANDARD
		.decode(padded)
		.map_err(|e| format!("Base64 decode failed: {e}"))
}

pub fn aes_gcm_decrypt(
	key: &[u8],
	iv: &[u8],
	aad: &[u8],
	ciphertext: &[u8],
) -> Result<Vec<u8>, String> {
	if iv.len() != 12 {
		return Err("AES-GCM IV must be 12 bytes".into());
	}
	let cipher =
		Aes256Gcm::new_from_slice(key).map_err(|_| "Invalid AES-256-GCM key".to_string())?;
	let nonce = Nonce::from_slice(iv);
	cipher
		.decrypt(
			nonce,
			Payload {
				msg: ciphertext,
				aad,
			},
		)
		.map_err(|_| "AES-GCM decryption failed".into())
}

pub fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], length: usize) -> Result<Vec<u8>, String> {
	let hk = Hkdf::<Sha256>::new(Some(salt), ikm);
	let mut okm = vec![0u8; length];
	hk.expand(info, &mut okm)
		.map_err(|_| "HKDF expansion failed".to_string())?;
	Ok(okm)
}

pub struct EcdhKeyPair {
	secret_key: SecretKey,
	public_key_bytes: Vec<u8>,
}

impl Drop for EcdhKeyPair {
	fn drop(&mut self) {
		self.public_key_bytes.zeroize();
	}
}

impl EcdhKeyPair {
	pub fn public_key(&self) -> String {
		base64_url_encode(&self.public_key_bytes)
	}

	/// Derives raw 32-byte ECDH shared secret matching Java `KeyAgreement.getInstance("ECDH").generateSecret()`.
	pub fn derive_shared_secret(&self, peer_public_key_bytes: &[u8]) -> Result<Vec<u8>, String> {
		let peer_pk = PublicKey::from_sec1_bytes(peer_public_key_bytes)
			.map_err(|e| format!("Invalid peer P-256 public key: {e}"))?;
		let shared =
			p256::ecdh::diffie_hellman(self.secret_key.to_nonzero_scalar(), peer_pk.as_affine());
		Ok(shared.raw_secret_bytes().to_vec())
	}
}

pub fn generate_ecdh_p256() -> Result<EcdhKeyPair, String> {
	let mut secret_key = None;
	for _ in 0..128 {
		let mut bytes = random_bytes(32);
		let candidate = SecretKey::from_slice(&bytes);
		bytes.zeroize();
		if let Ok(candidate) = candidate {
			secret_key = Some(candidate);
			break;
		}
	}
	let secret_key = secret_key.ok_or("Failed to generate a valid P-256 secret key")?;
	let public_key = secret_key.public_key();
	let encoded_point = public_key.to_encoded_point(false); // Uncompressed 65-byte SEC1 (0x04 || X || Y)
	Ok(EcdhKeyPair {
		secret_key,
		public_key_bytes: encoded_point.as_bytes().to_vec(),
	})
}

pub fn channel_aad(own_public: &str, peer_public: &str, proof: &str) -> Vec<u8> {
	format!(r#"["imgx-reader-channel-v1","{own_public}","{peer_public}","{proof}"]"#).into_bytes()
}

pub fn derive_channel_key(shared_secret: &[u8], proof: &str) -> Result<Vec<u8>, String> {
	hkdf_sha256(
		shared_secret,
		proof.as_bytes(),
		b"imgx-reader-channel-v1",
		32,
	)
}

pub fn open_sealed_pages(
	key_pair: &EcdhKeyPair,
	sealed: &SealedChannel,
	proof: &str,
) -> Result<Vec<ImgxPageAccess>, String> {
	if sealed.version != "imgx-reader-channel-v1" {
		return Err("IMGX sealed page channel invalid".into());
	}
	let peer_pub = base64_url_decode(&sealed.public_key)?;
	let mut shared = key_pair.derive_shared_secret(&peer_pub)?;

	let res = (|| -> Result<Vec<ImgxPageAccess>, String> {
		let mut ch_key = derive_channel_key(&shared, proof)?;
		let iv = base64_url_decode(&sealed.iv)?;
		let ct = base64_url_decode(&sealed.ciphertext)?;
		let aad = channel_aad(&key_pair.public_key(), &sealed.public_key, proof);

		let plain = aes_gcm_decrypt(&ch_key, &iv, &aad, &ct);
		ch_key.zeroize();
		let plain = plain?;

		let pages: Vec<ImgxPageAccess> = serde_json::from_slice(&plain)
			.map_err(|e| format!("Failed parsing sealed pages: {e}"))?;

		let mut out = Vec::with_capacity(pages.len());
		for page in pages {
			let Some(grant) = &page.grant else {
				out.push(page);
				continue;
			};
			let Some(ck) = &grant.channel_keys else {
				out.push(page);
				continue;
			};
			let decrypted = open_channel_keys(key_pair, sealed, proof, &shared, &page, ck)?;
			out.push(ImgxPageAccess {
				page_index: page.page_index,
				storage_key: page.storage_key,
				download_url: page.download_url,
				width: page.width,
				height: page.height,
				grant: Some(ImgxGrant {
					version: grant.version,
					algorithm: grant.algorithm.clone(),
					image_id: grant.image_id.clone(),
					issued_at: grant.issued_at,
					expires_at: grant.expires_at,
					nonce: grant.nonce.clone(),
					key_nonce: grant.key_nonce.clone(),
					signature: grant.signature.clone(),
					wrapped_decode_key: decrypted
						.wrapped_decode_key
						.or_else(|| grant.wrapped_decode_key.clone()),
					wrapped_content_key: decrypted
						.wrapped_content_key
						.or_else(|| grant.wrapped_content_key.clone()),
					wrapped_v4_key: decrypted
						.wrapped_v4_key
						.or_else(|| grant.wrapped_v4_key.clone()),
					decode_key: decrypted.decode_key.or_else(|| grant.decode_key.clone()),
					channel_keys: None,
				}),
			});
		}
		Ok(out)
	})();

	shared.zeroize();
	res
}

fn open_channel_keys(
	key_pair: &EcdhKeyPair,
	sealed: &SealedChannel,
	proof: &str,
	shared: &[u8],
	page: &ImgxPageAccess,
	ck: &ChannelKeys,
) -> Result<DecryptedChannelKeys, String> {
	if ck.version != "IMGX-READER-PAGE-KEY-v1" {
		return Err(format!("IMGX page key version unsupported: {}", ck.version));
	}
	let mut page_key = hkdf_sha256(shared, proof.as_bytes(), b"IMGX-READER-PAGE-KEY-v1", 32)?;

	let res = (|| -> Result<DecryptedChannelKeys, String> {
		let grant = page.grant.as_ref().ok_or("Missing grant on page")?;
		let issued_at = grant
			.issued_at
			.map(|v| v.to_string())
			.unwrap_or_else(|| "null".to_string());
		let expires_at = grant
			.expires_at
			.map(|v| v.to_string())
			.unwrap_or_else(|| "null".to_string());

		let aad = format!(
			r#"["{}",["{}","{}","{}"],{},"{}","{}",{},{},"{}","{}"]"#,
			ck.version,
			key_pair.public_key(),
			sealed.public_key,
			proof,
			page.page_index,
			page.storage_key,
			grant.image_id.as_deref().unwrap_or(""),
			issued_at,
			expires_at,
			grant.nonce.as_deref().unwrap_or(""),
			grant.signature.as_deref().unwrap_or(""),
		)
		.into_bytes();

		let iv = base64_url_decode(&ck.iv)?;
		let ct = base64_url_decode(&ck.ciphertext)?;
		let plain = aes_gcm_decrypt(&page_key, &iv, &aad, &ct)?;
		serde_json::from_slice(&plain).map_err(|e| format!("Failed parsing channel keys: {e}"))
	})();

	page_key.zeroize();
	res
}

pub fn open_sealed_capability(
	key_pair: &EcdhKeyPair,
	sealed: &SealedChannel,
	proof: &str,
) -> Result<ReaderCapability, String> {
	if sealed.version != "imgx-reader-channel-v1" {
		return Err("IMGX sealed channel invalid".into());
	}
	let peer_pub = base64_url_decode(&sealed.public_key)?;
	let mut shared = key_pair.derive_shared_secret(&peer_pub)?;

	let res = (|| -> Result<ReaderCapability, String> {
		let mut ch_key = derive_channel_key(&shared, proof)?;
		let iv = base64_url_decode(&sealed.iv)?;
		let ct = base64_url_decode(&sealed.ciphertext)?;
		let aad = channel_aad(&key_pair.public_key(), &sealed.public_key, proof);

		let plain = aes_gcm_decrypt(&ch_key, &iv, &aad, &ct);
		ch_key.zeroize();
		let plain = plain?;

		let list: Vec<ReaderCapability> = serde_json::from_slice(&plain)
			.map_err(|e| format!("Failed parsing capability: {e}"))?;
		list.into_iter()
			.next()
			.ok_or_else(|| "IMGX capability empty".to_string())
	})();

	shared.zeroize();
	res
}

pub fn public_key_hash(public_key_b64_url: &str) -> Result<String, String> {
	let raw = base64_url_decode(public_key_b64_url)?;
	let digest = Sha256::digest(&raw);
	Ok(hex::encode(digest))
}

pub fn unwrap_grant_key(
	grant: &ImgxGrant,
	storage_key: &str,
	field_name: &str,
) -> Result<Vec<u8>, String> {
	let wrapped_field = match field_name {
		"wrappedV4Key" => grant.wrapped_v4_key.as_deref(),
		"wrappedContentKey" => grant.wrapped_content_key.as_deref(),
		"wrappedDecodeKey" => grant.wrapped_decode_key.as_deref(),
		_ => None,
	}
	.ok_or_else(|| format!("IMGX {field_name} missing"))?;

	let mut wrapped = base64_url_decode(wrapped_field)?;
	if wrapped.len() != 32 {
		wrapped.zeroize();
		return Err(format!("IMGX {field_name} invalid"));
	}

	let grant_string = [
		"IMGX-GRANT-WRAP-v1".to_string(),
		grant.version.map(|v| v.to_string()).unwrap_or_default(),
		grant.algorithm.clone().unwrap_or_default(),
		grant.image_id.clone().unwrap_or_default(),
		grant.issued_at.map(|v| v.to_string()).unwrap_or_default(),
		grant.expires_at.map(|v| v.to_string()).unwrap_or_default(),
		grant.nonce.clone().unwrap_or_default(),
		grant.key_nonce.clone().unwrap_or_default(),
		grant.signature.clone().unwrap_or_default(),
		storage_key.trim_start_matches('/').to_string(),
	]
	.join(".");

	let mut wrap_key = derive_wrap_key(&grant_string, 32);
	for i in 0..wrapped.len() {
		wrapped[i] ^= wrap_key[i];
	}
	wrap_key.zeroize();
	Ok(wrapped)
}

fn unwrap_decode_key(grant: &ImgxGrant, storage_key: &str) -> Result<Vec<u8>, String> {
	if grant.wrapped_decode_key.is_some() {
		return unwrap_grant_key(grant, storage_key, "wrappedDecodeKey");
	}
	let raw = grant
		.decode_key
		.as_deref()
		.ok_or_else(|| "IMGX decode key missing".to_string())?;
	base64_url_decode(raw)
}

fn derive_wrap_key(input: &str, length: usize) -> Vec<u8> {
	let mut output = vec![0u8; length];
	let mut hash = fnv1a(input.as_bytes());
	for (index, byte) in output.iter_mut().enumerate() {
		if index % 4 == 0 {
			hash = xorshift32(hash.wrapping_add(index as u64).wrapping_add(GOLDEN));
		}
		*byte = ((hash >> ((index % 4) * 8)) & 0xFF) as u8;
	}
	output
}

fn fnv1a(bytes: &[u8]) -> u64 {
	let mut hash: u64 = 2_166_136_261;
	for &b in bytes {
		hash ^= b as u64;
		hash = (hash.wrapping_mul(16_777_619)) & 0xFFFF_FFFF;
	}
	if hash == 0 { GOLDEN } else { hash }
}

fn xorshift32(input: u64) -> u64 {
	let mut value = input & 0xFFFF_FFFF;
	value ^= (value << 13) & 0xFFFF_FFFF;
	value ^= value >> 17;
	value ^= (value << 5) & 0xFFFF_FFFF;
	value & 0xFFFF_FFFF
}

pub fn decode_protected_page(
	encrypted: &[u8],
	grant: &ImgxGrant,
	storage_key: &str,
) -> Result<Vec<u8>, String> {
	if encrypted.len() <= 13 || four_cc(encrypted, 0) != Some(b"IMGX") {
		return Err("IMGX magic invalid".into());
	}
	match encrypted[4] {
		2 => decode_imgx_v2(encrypted, grant, storage_key),
		3 => decode_imgx_v3_path(encrypted, grant, storage_key),
		4 => {
			let mut key = unwrap_grant_key(grant, storage_key, "wrappedV4Key")?;
			let res = decode_imgx_v4(
				encrypted,
				&key,
				grant.image_id.as_deref().unwrap_or(""),
				storage_key,
			);
			key.zeroize();
			res
		}
		v => Err(format!("IMGX version unsupported: {v}")),
	}
}

fn decode_imgx_v2(
	encrypted: &[u8],
	grant: &ImgxGrant,
	storage_key: &str,
) -> Result<Vec<u8>, String> {
	let mut payload = encrypted[13..].to_vec();
	let mut key = unwrap_decode_key(grant, storage_key)?;
	if key.len() < 4 {
		key.zeroize();
		return Err("IMGX v2 decode key too short".into());
	}
	unshuffle_bytes(&mut payload, &key);
	xor_decrypt_bytes(&mut payload, &key);
	key.zeroize();
	Ok(payload)
}

fn decode_imgx_v3_path(
	encrypted: &[u8],
	grant: &ImgxGrant,
	storage_key: &str,
) -> Result<Vec<u8>, String> {
	let mut intermediate = decode_imgx_v3(encrypted, grant, storage_key)?;
	let imx4 = match extract_imx4_from_webp(&intermediate) {
		Ok(Some(chunk)) => chunk,
		Ok(None) => return Ok(intermediate),
		Err(e) => {
			intermediate.zeroize();
			return Err(e);
		}
	};
	intermediate.zeroize();

	let mut key = unwrap_grant_key(grant, storage_key, "wrappedV4Key")?;
	let res = decode_imgx_v4(
		&imx4,
		&key,
		grant.image_id.as_deref().unwrap_or(""),
		storage_key,
	);
	key.zeroize();
	res
}

fn decode_imgx_v3(
	encrypted: &[u8],
	grant: &ImgxGrant,
	storage_key: &str,
) -> Result<Vec<u8>, String> {
	if encrypted.len() <= 41 || encrypted[4] != 3 {
		return Err("IMGX v3 payload invalid".into());
	}
	let width = i32::from_be_bytes(encrypted[5..9].try_into().unwrap());
	let height = i32::from_be_bytes(encrypted[9..13].try_into().unwrap());
	if width <= 0 || height <= 0 {
		return Err("IMGX v3 dimensions invalid".into());
	}
	let mut key = unwrap_grant_key(grant, storage_key, "wrappedContentKey")?;
	let aad = [
		"IMGX-v3".to_string(),
		grant.image_id.as_deref().unwrap_or("").trim().to_string(),
		storage_key.trim_start_matches('/').to_string(),
		width.to_string(),
		height.to_string(),
	]
	.join(".")
	.into_bytes();

	let res = aes_gcm_decrypt(&key, &encrypted[13..25], &aad, &encrypted[25..]);
	key.zeroize();
	res
}

fn extract_imx4_from_webp(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
	if bytes.len() < 12 || four_cc(bytes, 0) != Some(b"RIFF") || four_cc(bytes, 8) != Some(b"WEBP")
	{
		return Ok(None);
	}
	let riff_size = i32::from_le_bytes(bytes[4..8].try_into().unwrap()) as i64;
	if riff_size + 8 != bytes.len() as i64 {
		return Err("IMGX WebP container invalid".into());
	}

	let mut payload: Option<Vec<u8>> = None;
	let mut chunks = 0usize;
	let mut offset = 12usize;

	while offset < bytes.len() {
		chunks += 1;
		if chunks > 1024 || offset + 8 > bytes.len() {
			return Err("IMGX WebP chunks invalid".into());
		}
		let size_i32 = i32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
		if size_i32 < 0 {
			return Err("IMGX WebP chunk size negative".into());
		}
		let size = size_i32 as usize;
		let data_end = offset + 8 + size;
		let padded_end = data_end + (size & 1);
		if padded_end > bytes.len() {
			return Err("IMGX WebP chunk truncated".into());
		}

		if four_cc(bytes, offset) == Some(b"IMX4") {
			if payload.is_some()
				|| size <= 78
				|| four_cc(bytes, offset + 8) != Some(b"IMGX")
				|| bytes[offset + 12] != 4
			{
				return Err("IMGX protected chunk invalid".into());
			}
			payload = Some(bytes[offset + 8..data_end].to_vec());
		}
		offset = padded_end;
	}

	Ok(payload)
}

pub fn decode_imgx_v4(
	payload: &[u8],
	key: &[u8],
	image_id: &str,
	storage_key: &str,
) -> Result<Vec<u8>, String> {
	if payload.len() <= 78 || four_cc(payload, 0) != Some(b"IMGX") || payload[4] != 4 {
		return Err("IMGX v4 file invalid".into());
	}
	let header = &payload[0..78];
	let mut derived = hkdf_sha256(key, &header[13..45], b"IMGX-v4.envelope", 64)?;

	let mut envelope_key = [0u8; 32];
	let mut content_key = [0u8; 32];
	envelope_key.copy_from_slice(&derived[0..32]);
	content_key.copy_from_slice(&derived[32..64]);
	derived.zeroize();

	let res = (|| -> Result<Vec<u8>, String> {
		let context_json = format!(
			r#"["IMGX-v4","{}","{}"]"#,
			image_id,
			storage_key.trim_start_matches('/')
		)
		.into_bytes();

		let mut env_aad = Vec::with_capacity(57 + context_json.len());
		env_aad.extend_from_slice(&header[0..57]);
		env_aad.extend_from_slice(&context_json);

		let envelope = aes_gcm_decrypt(&envelope_key, &header[45..57], &env_aad, &header[57..78])?;
		if envelope.is_empty() {
			return Err("IMGX v4 envelope empty".into());
		}

		let profile = envelope[0];
		let body = &payload[78..];
		let mut content_aad = Vec::with_capacity(78 + context_json.len());
		content_aad.extend_from_slice(header);
		content_aad.extend_from_slice(&context_json);

		match profile {
			1 => {
				if body.len() < 12 {
					return Err("IMGX p01 payload too short".into());
				}
				aes_gcm_decrypt(&content_key, &body[0..12], &content_aad, &body[12..])
			}
			2 => {
				// ChaCha20-Poly1305 IETF: nonce=body[0..12], ct+tag=body[12..]
				if body.len() < 12 {
					return Err("IMGX p02 payload too short".into());
				}
				p02_decrypt(&content_key, &body[0..12], &body[12..], &content_aad)
			}
			3 => {
				// XChaCha20-Poly1305 IETF: nonce=body[0..24], ct+tag=body[24..]
				if body.len() < 24 {
					return Err("IMGX p03 payload too short".into());
				}
				p03_decrypt(&content_key, &body[0..24], &body[24..], &content_aad)
			}
			4 => p04_decrypt(&content_key, body, &content_aad), // XSalsa20-Poly1305 secretbox: nonce(24)||mac(16)||ct; plain=sha256(aad)||image
			5 => {
				// secretstream xchacha20poly1305: header(24)+chunks of +17
				let plain_bytes = if envelope.len() >= 5 {
					usize::try_from(i32::from_be_bytes(envelope[1..5].try_into().unwrap()))
						.map_err(|_| "IMGX p05 plaintext length invalid".to_string())?
				} else {
					body.len()
				};
				if plain_bytes > body.len() {
					return Err("IMGX p05 plaintext length invalid".into());
				}
				p05_decrypt_stream(&content_key, body, &content_aad, plain_bytes)
			}
			6 => {
				// AES-CBC + HMAC-SHA512; HKDF(contentKey, "IMGX-v4.p06") → 64B key
				let mut p06_key = hkdf_sha256(&content_key, &[0u8; 32], b"IMGX-v4.p06", 64)?;
				let out = p06_decrypt(&p06_key, body, &content_aad);
				p06_key.zeroize();
				out
			}
			7 => {
				// AES-GCM-SIV: nonce=body[0..12], ciphertext+tag=body[12..]
				if body.len() < 12 {
					return Err("IMGX p07 payload too short".into());
				}
				p07_decrypt(&content_key, &body[0..12], &body[12..], &content_aad)
			}
			8 => {
				// AES-SIV (RFC 5297): HKDF(contentKey, "IMGX-v4.p08") → 64B key; body=tag||ct
				let mut siv_key = hkdf_sha256(&content_key, &[0u8; 32], b"IMGX-v4.p08", 64)?;
				let out = p08_decrypt(&siv_key, body, &content_aad);
				siv_key.zeroize();
				out
			}
			9 => {
				// AEGIS-256: nonce=body[0..32], ciphertext+tag=body[32..]
				if body.len() < 32 {
					return Err("IMGX p09 payload too short".into());
				}
				p09_decrypt(&content_key, &body[0..32], &body[32..], &content_aad)
			}
			10 => {
				// AEGIS-128L: key=contentKey[0..16], nonce=body[0..16], ct+tag=body[16..]
				if body.len() < 16 {
					return Err("IMGX p10 payload too short".into());
				}
				p10_decrypt(&content_key[0..16], &body[0..16], &body[16..], &content_aad)
			}
			p => Err(format!("IMGX v4 profile unsupported: p0{p}")),
		}
	})();

	envelope_key.zeroize();
	content_key.zeroize();
	res
}

fn seed_from_key(key: &[u8]) -> u64 {
	let raw = u32::from_be_bytes(key[0..4].try_into().unwrap()) as u64;
	if raw == 0 { GOLDEN } else { raw }
}

fn unshuffle_bytes(data: &mut [u8], key: &[u8]) {
	if data.len() <= 1 {
		return;
	}
	let mut indices = vec![0usize; data.len()];
	let mut seed = seed_from_key(key);
	for i in (1..data.len()).rev() {
		seed = xorshift32(seed);
		indices[i] = (seed % ((i + 1) as u64)) as usize;
	}
	for (i, &j) in indices.iter().enumerate().skip(1) {
		if i != j {
			data.swap(i, j);
		}
	}
}

fn xor_decrypt_bytes(data: &mut [u8], key: &[u8]) {
	for (i, byte) in data.iter_mut().enumerate() {
		*byte ^= key[i % key.len()];
	}
}

fn four_cc(bytes: &[u8], offset: usize) -> Option<&[u8; 4]> {
	let end = offset.checked_add(4)?;
	bytes.get(offset..end)?.try_into().ok()
}

// https://github.com/keiyoushi/extensions-source/blob/main/lib-multisrc/bfang/src/eu/kanade/tachiyomi/multisrc/bfang/ImgxAccessClient.kt
type HmacSha256 = Hmac<Sha256>;

const PROOF_VERSION: &str = "imgx-page-access-proof-v3";

pub struct ImgxAccessClient {
	base_url: String,
	chapter_url: String,
	html: Document,
	key_pair: EcdhKeyPair,
	sequence: u64,
}

impl ImgxAccessClient {
	pub fn new(
		base_url: impl Into<String>,
		chapter_url: impl Into<String>,
		html: Document,
	) -> Result<Self, String> {
		Ok(Self {
			base_url: base_url.into(),
			chapter_url: chapter_url.into(),
			html,
			key_pair: generate_ecdh_p256()?,
			sequence: 0,
		})
	}

	pub fn fetch_pages(
		&mut self,
		media: &[ReaderMediaEntry],
		total_pages: usize,
	) -> Result<Vec<ImgxPageAccess>, String> {
		let config = Self::parse_bootstrap_config(&self.html)?;

		let page_indexes: Vec<usize> = if !media.is_empty() {
			media.iter().map(|m| m.page_index).collect()
		} else {
			(0..total_pages).collect()
		};

		if config.bootstrap_url.trim().is_empty() {
			return Err(format!(
				"IMGX document capability required — site withheld reader-instance token (path={} chapterId={} pages={})",
				config.request_path,
				config.chapter_id,
				page_indexes.len()
			));
		}

		let bootstrap_proof = base64_url_encode(&random_bytes(32));
		let bootstrap_req = BootstrapRequest {
			reader_public_key: self.key_pair.public_key(),
			bootstrap_proof: bootstrap_proof.clone(),
			initial_page_indexes: config.initial_indexes.clone(),
		};

		let bootstrap_url = format!("{}{}", self.base_url, config.bootstrap_url);
		let bootstrap: BootstrapResponse = post_json(
			&bootstrap_url,
			&self.base_url,
			&self.chapter_url,
			&bootstrap_req,
			"IMGX bootstrap",
		)?;

		let sealed_cap = bootstrap
			.sealed_capability
			.as_ref()
			.filter(|_| bootstrap.ok)
			.ok_or_else(|| {
				format!(
					"IMGX bootstrap failed: {}",
					bootstrap.code.as_deref().unwrap_or("unknown")
				)
			})?;

		let capability = open_sealed_capability(&self.key_pair, sealed_cap, &bootstrap_proof)?;
		if Some(capability.reader_instance_id.as_str()) != bootstrap.reader_instance_id.as_deref() {
			return Err("IMGX reader instance mismatch".into());
		}

		let server_time = bootstrap
			.server_time
			.ok_or_else(|| "IMGX bootstrap missing serverTime".to_string())?;

		let mut granted: BTreeMap<usize, ImgxPageAccess> = BTreeMap::new();
		if let Some(sealed_initial) = &bootstrap.sealed_initial_pages {
			for page in open_sealed_pages(&self.key_pair, sealed_initial, &bootstrap_proof)? {
				granted.insert(page.page_index, page);
			}
		}

		let remaining: Vec<usize> = page_indexes
			.iter()
			.copied()
			.filter(|idx| !granted.contains_key(idx))
			.collect();

		let cap_secret = base64_url_decode(&capability.secret)?;
		let pub_key_hash = public_key_hash(&self.key_pair.public_key())?;

		for indexes in remaining.chunks(10) {
			self.sequence = self
				.sequence
				.checked_add(1)
				.ok_or_else(|| "IMGX page access sequence exhausted".to_string())?;
			let material = Self::build_proof_material(
				&capability.reader_instance_id,
				config.chapter_id,
				&config.request_path,
				indexes,
				server_time,
				self.sequence,
				&pub_key_hash,
			);

			let mut mac = <HmacSha256 as Mac>::new_from_slice(&cap_secret)
				.map_err(|_| "Invalid capability HMAC secret".to_string())?;
			mac.update(&material);
			let signature = base64_url_encode(&mac.finalize().into_bytes());

			let req = PageAccessRequest {
				page_indexes: indexes.to_vec(),
				page_access_proof: PageAccessProof {
					version: PROOF_VERSION.to_string(),
					reader_instance_id: capability.reader_instance_id.clone(),
					issued_at: server_time,
					sequence: self.sequence,
					proof: signature.clone(),
				},
				reader_public_key: self.key_pair.public_key(),
			};

			let request_url = format!("{}{}", self.base_url, config.request_path);
			let response: PageAccessResponse = post_json(
				&request_url,
				&self.base_url,
				&self.chapter_url,
				&req,
				"IMGX page access",
			)?;

			let sealed_pages = response
				.sealed_pages
				.as_ref()
				.filter(|_| response.ok)
				.ok_or_else(|| {
					format!(
						"IMGX page access failed: {}",
						response.code.as_deref().unwrap_or("unknown")
					)
				})?;

			for page in open_sealed_pages(&self.key_pair, sealed_pages, &signature)? {
				granted.insert(page.page_index, page);
			}
		}

		if !media.is_empty() {
			Ok(media
				.iter()
				.filter_map(|entry| granted.remove(&entry.page_index))
				.collect())
		} else {
			Ok(page_indexes
				.iter()
				.filter_map(|idx| granted.remove(idx))
				.collect())
		}
	}

	pub fn parse_bootstrap_config(document: &Document) -> Result<ReaderBootstrapConfig, String> {
		let scripts_text = document
			.select("script")
			.map(|scripts| {
				scripts
					.filter_map(|element| element.html())
					.collect::<Vec<_>>()
					.join("\n")
			})
			.unwrap_or_default();
		let all_text = scripts_text;

		let re_req_path = Regex::new(r#"requestPath:\s*"([^"]+)""#)
			.map_err(|error| format!("Invalid requestPath pattern: {error}"))?;
		let re_chapter_id = Regex::new(r#"chapterId:\s*(\d+)"#)
			.map_err(|error| format!("Invalid chapterId pattern: {error}"))?;
		let re_bootstrap_url = Regex::new(r#"bootstrapUrl:\s*"([^"]*)""#)
			.map_err(|error| format!("Invalid bootstrapUrl pattern: {error}"))?;
		let re_initial_indexes = Regex::new(r#"initialIndexes:\s*\[([^\]]*)\]"#)
			.map_err(|error| format!("Invalid initialIndexes pattern: {error}"))?;

		let request_path = re_req_path
			.captures(&all_text)
			.and_then(|c| c.get(1))
			.map(|m| m.as_str().to_string());
		let chapter_id = re_chapter_id
			.captures(&all_text)
			.and_then(|c| c.get(1))
			.and_then(|m| m.as_str().parse::<i64>().ok());
		let bootstrap_url = re_bootstrap_url
			.captures(&all_text)
			.and_then(|c| c.get(1))
			.map(|m| m.as_str().to_string())
			.unwrap_or_default();
		let initial_indexes: Vec<usize> = re_initial_indexes
			.captures(&all_text)
			.and_then(|c| c.get(1))
			.map(|m| {
				m.as_str()
					.split(',')
					.filter_map(|s| s.trim().parse::<usize>().ok())
					.collect()
			})
			.unwrap_or_default();

		if let (Some(req_path), Some(chap_id)) = (request_path, chapter_id) {
			return Ok(ReaderBootstrapConfig {
				request_path: req_path,
				chapter_id: chap_id,
				bootstrap_url,
				initial_indexes,
			});
		}

		let root = document
			.select_first("[data-reader-lazy-pages]")
			.ok_or_else(|| "IMGX reader metadata missing".to_string())?;

		let access_url = root.attr("data-reader-imgx-access-url").unwrap_or_default();
		if access_url.trim().is_empty() {
			return Err("IMGX access URL missing".into());
		}

		let track_token = root
			.attr("data-reader-view-track-token")
			.unwrap_or_default();
		let attr_chapter_id = track_token
			.split('.')
			.next()
			.and_then(|s| s.parse::<i64>().ok())
			.or(chapter_id)
			.ok_or_else(|| "IMGX chapter id missing".to_string())?;

		let total_pages = root
			.attr("data-reader-total-pages")
			.and_then(|s| s.parse::<usize>().ok())
			.unwrap_or(0);

		Ok(ReaderBootstrapConfig {
			request_path: access_url,
			chapter_id: attr_chapter_id,
			bootstrap_url,
			initial_indexes: if total_pages > 0 {
				vec![total_pages - 1]
			} else {
				Vec::new()
			},
		})
	}

	pub fn build_proof_material(
		reader_instance_id: &str,
		chapter_id: i64,
		request_path: &str,
		page_indexes: &[usize],
		issued_at: i64,
		sequence: u64,
		public_key_hash: &str,
	) -> Vec<u8> {
		let indexes_str = page_indexes
			.iter()
			.map(|i| i.to_string())
			.collect::<Vec<_>>()
			.join(",");
		format!(
            r#"["{PROOF_VERSION}","{reader_instance_id}",{chapter_id},"{request_path}","",[{indexes_str}],{issued_at},{sequence},"{public_key_hash}"]"#
        )
        .into_bytes()
	}

	pub fn encrypted_media(document: &Document) -> Result<Vec<ReaderMediaEntry>, String> {
		let media_json = document
			.select_first("[data-reader-lazy-pages]")
			.and_then(|element| element.attr("data-reader-imgx-media"))
			.unwrap_or_default();

		let decoded = if media_json.trim().is_empty() {
			let scripts_text = document
				.select("script")
				.map(|scripts| {
					scripts
						.filter_map(|element| element.html())
						.collect::<Vec<_>>()
						.join("\n")
				})
				.unwrap_or_default();
			let re_script_media = Regex::new(r#"media:\s*(\[[\s\S]*?\])\s*,\s*\n\s*connection:"#)
				.map_err(|error| format!("Invalid media pattern: {error}"))?;
			re_script_media
				.captures(&scripts_text)
				.and_then(|c| c.get(1))
				.map(|m| m.as_str().to_string())
				.unwrap_or_default()
		} else {
			decode_url_component(&media_json).unwrap_or(media_json)
		};

		if decoded.trim().is_empty() {
			return Ok(Vec::new());
		}

		let media: Vec<ReaderMediaEntry> = serde_json::from_str(&decoded)
			.map_err(|error| format!("Failed parsing IMGX media: {error}"))?;
		Ok(media
			.into_iter()
			.filter(|entry| {
				entry.storage_key.starts_with("chapters/")
					&& !entry.storage_key.ends_with("/0.js")
					&& !entry.download_url.ends_with("/0.js")
			})
			.collect())
	}
}

fn post_json<T, R>(
	url: &str,
	origin: &str,
	referer: &str,
	payload: &T,
	request_name: &str,
) -> Result<R, String>
where
	T: Serialize,
	R: DeserializeOwned,
{
	let body = serde_json::to_vec(payload)
		.map_err(|error| format!("{request_name} JSON serialization error: {error}"))?;
	let request = Request::post(url)
		.map_err(|error| format!("{request_name} request setup error: {error:?}"))?
		.header("Accept", "application/json")
		.header("Content-Type", "application/json")
		.header("Origin", origin)
		.header("Referer", referer)
		.body(body);

	request
		.json_owned()
		.map_err(|error| format!("{request_name} response error: {error:?}"))
}
