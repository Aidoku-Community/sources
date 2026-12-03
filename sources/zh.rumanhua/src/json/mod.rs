mod decrypt;

pub use decrypt::decrypt_params;

use aidoku::{
	Result,
	alloc::{String, Vec},
	error,
};
use serde::Deserialize;

fn unescape_js_string(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	let mut chars = s.chars();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match chars.next() {
			Some('u') => {
				let hex: String = chars.by_ref().take(4).collect();
				match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
					Some(ch) => out.push(ch),
					None => {
						out.push('\\');
						out.push('u');
						out.push_str(&hex);
					}
				}
			}
			Some('n') => out.push('\n'),
			Some('t') => out.push('\t'),
			Some('r') => out.push('\r'),
			Some('b') => out.push('\u{8}'),
			Some('f') => out.push('\u{c}'),
			Some('v') => out.push('\u{b}'),
			Some(other) => out.push(other),
			None => out.push('\\'),
		}
	}
	out
}

pub fn extract_params(html: &str) -> Option<String> {
	let patterns = ["params = '", "params = \"", "params='", "params=\""];
	for pattern in patterns {
		if let Some(pos) = html.find(pattern) {
			let start = pos + pattern.len();
			let quote_char = pattern.chars().last()?;
			let sub = &html[start..];
			if let Some(end) = sub.find(quote_char) {
				return Some(unescape_js_string(&sub[..end]));
			}
		}
	}
	None
}

#[derive(Deserialize)]
struct ParamsJson {
	images: Vec<String>,
}

pub fn parse_images_from_html(html_str: &str) -> Result<Vec<String>> {
	let params_val = extract_params(html_str).ok_or_else(|| {
		let len = html_str.chars().count();
		let sample = html_str.chars().take(150).collect::<String>();
		error!("No params. Chars: {}. Preview: {}", len, sample)
	})?;

	let decrypted = decrypt_params(&params_val)
		.ok_or_else(|| error!("DecryptErr. Params len: {}", params_val.len()))?;

	let params_json: ParamsJson = serde_json::from_str(&decrypted)
		.map_err(|e| error!("ParseErr: {:?}. Decrypted: {}", e, decrypted))?;

	Ok(params_json.images)
}
