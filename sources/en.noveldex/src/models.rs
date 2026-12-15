use aidoku::{Result, alloc::String, prelude::*};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Encryption {
	encrypted_base64: String,
	partial_key_hint: String,
	timestamp: u64,
	client_nonce: String,
}

impl Encryption {
	pub fn decode(&self, body: &str) -> Result<String> {
		let encoded = vinetheme::text(body, &self.encrypted_base64)?;
		let mut bytes = STANDARD
			.decode(encoded.as_bytes())
			.map_err(|_| error!("Invalid chapter data"))?;
		let seed = format!(
			"{}|{}|{}",
			self.partial_key_hint, self.timestamp, self.client_nonce
		);
		// Only the low byte of each FNV-1a step contributes to the reader's key.
		let mut hash = seed
			.encode_utf16()
			.fold(0xc5u8, |h, c| (h ^ c as u8).wrapping_mul(0x93));
		let mut key = [0; 32];
		for (i, byte) in key.iter_mut().enumerate() {
			hash = (hash ^ (i as u8).wrapping_mul(0xb9)).wrapping_mul(0x93);
			*byte = hash;
		}
		for (byte, mask) in bytes.iter_mut().zip(key.iter().cycle()) {
			*byte ^= mask;
		}
		let mut text = String::from_utf8(bytes).map_err(|_| error!("Invalid chapter text"))?;
		text.retain(|c| !matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}'));
		Ok(text)
	}
}
