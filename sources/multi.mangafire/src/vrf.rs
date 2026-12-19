// reference: https://github.com/keiyoushi/extensions-source/blob/d39460e4fa78c36ea33b51eead0e2a8539167833/src/all/mangafire/src/eu/kanade/tachiyomi/extension/all/mangafire/VrfSigner.kt
use crate::BASE_URL;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use aidoku::{
	Result,
	alloc::{String, Vec},
	imports::{
		defaults::{DefaultValue, defaults_get_json, defaults_set},
		js::WebView,
		net::Request,
		std::sleep,
	},
	prelude::*,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;

const KEYS_KEY: &str = "keys";

// Runs before the site's scripts: records the keys its script imports, then signs a request to read the prefix.
const KEYS_SCRIPT: &str = r#"<head><script type="module">
const keys = {};
const importKey = SubtleCrypto.prototype.importKey;
SubtleCrypto.prototype.importKey = function (format, key, algorithm) {
	keys[algorithm.name ?? algorithm] = Array.from(new Uint8Array(key));
	return importKey.apply(this, arguments);
};
try {
	const site = await import(document.querySelector('[href*="/polyfill-"]').href);
	const sign = Object.values(site).find((value) => typeof value === 'function' && value.length === 2);
	const { url } = await sign({ url: location.origin + '/api/v2/me' }, (config) => config.url);
	const prefix = new URL(url).searchParams.get('vrf').split('.')[0];
	window.__aidokuKeys = JSON.stringify({ prefix, sign_key: keys['HMAC'], data_key: keys['AES-GCM'] });
} catch (error) {
	window.__aidokuKeys = 'error: ' + error;
}
</script>"#;

// The site's keys change with each of its builds.
#[derive(Deserialize)]
pub struct Keys {
	prefix: String,
	sign_key: Vec<u8>,
	data_key: [u8; 32],
}

impl Keys {
	pub fn get() -> Result<Self> {
		defaults_get_json(KEYS_KEY).or_else(|_| Self::refresh())
	}

	// Reads and stores keys from the homepage WebView
	pub fn refresh() -> Result<Self> {
		let home = Request::get(BASE_URL)?.string()?;
		let view = WebView::new();
		view.load_html_blocking(&home.replacen("<head>", KEYS_SCRIPT, 1), Some(BASE_URL))?;
		for _ in 0..20 {
			let json = view.eval("window.__aidokuKeys ?? 'pending'")?;
			if let Some(error) = json.strip_prefix("error: ") {
				bail!("Failed to read the site's keys: {error}");
			}
			if json != "pending" {
				let keys = serde_json::from_str(&json)?;
				defaults_set(KEYS_KEY, DefaultValue::String(json));
				return Ok(keys);
			}
			sleep(1);
		}
		bail!("Timed out reading the site's keys")
	}

	// The signature covers the encoded path and query, in a ten-minute window.
	pub fn sign(&self, target: &str, now: i64) -> String {
		let mut period = Vec::new();
		let mut window = now / 600;
		loop {
			period.push(char::from_digit((window % 36) as u32, 36).unwrap_or('0'));
			window /= 36;
			if window == 0 {
				break;
			}
		}
		let period: String = period.into_iter().rev().collect();
		let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.sign_key)
			.expect("hmac accepts any key length");
		mac.update(format!("{period}\n{target}").as_bytes());
		format!(
			"{}.{period}.{}",
			self.prefix,
			URL_SAFE_NO_PAD.encode(&mac.finalize().into_bytes()[..12])
		)
	}

	// A 12-byte IV precedes the AES-GCM ciphertext of the raw-deflated body.
	pub fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>> {
		if data.len() < 12 {
			bail!("Invalid encrypted response");
		}
		let (iv, ciphertext) = data.split_at(12);
		let compressed = Aes256Gcm::new(&self.data_key.into())
			.decrypt(Nonce::from_slice(iv), ciphertext)
			.map_err(|_| error!("Failed to decrypt the response"))?;
		miniz_oxide::inflate::decompress_to_vec(&compressed)
			.map_err(|_| error!("Failed to inflate the response"))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku::alloc::vec;
	use aidoku_test::aidoku_test;

	// keys from 18/12/26
	fn keys() -> Keys {
		Keys {
			prefix: "utl".into(),
			sign_key: vec![
				0x09, 0x4a, 0x0f, 0x89, 0xc9, 0x82, 0x4d, 0xc1, 0xc3, 0x98, 0x67, 0xde, 0x5a, 0xd3,
				0x76, 0xc0, 0x17, 0x3f, 0x4f, 0x48, 0x55, 0x4d, 0x3b, 0xed, 0x80, 0x87, 0x32, 0xde,
				0x70, 0x13, 0x2e, 0x96,
			],
			data_key: [
				0xb6, 0x0c, 0xea, 0xe8, 0xb0, 0x03, 0xf9, 0xd2, 0xe4, 0x4e, 0x28, 0xcd, 0x96, 0xbc,
				0x90, 0xb0, 0x41, 0xc6, 0x75, 0xb0, 0x5a, 0x20, 0x62, 0xbb, 0xad, 0x46, 0x03, 0x2e,
				0xe2, 0x78, 0x3e, 0xc7,
			],
		}
	}

	#[aidoku_test]
	fn signs_request() {
		assert_eq!(
			keys().sign("/api/v2/titles/dkw", 1797569111),
			"utl.1s7os.NytTtPHPfqUtiovb"
		);
	}

	#[aidoku_test]
	fn decrypts_response() {
		let data = [
			0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x24, 0xbb,
			0x69, 0xb2, 0x2d, 0x03, 0x5e, 0x2c, 0x9c, 0x93, 0xde, 0xc0, 0xca, 0xd7, 0xab, 0xdb,
			0x24, 0x2c, 0xdf, 0x00, 0xa2, 0x3a, 0xa5, 0x34, 0x65, 0x64, 0x4d, 0xb6, 0x5b,
		];
		assert_eq!(keys().decrypt(&data).unwrap(), br#"{"data":[]}"#);
	}
}
