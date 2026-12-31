use aidoku::{
	Result,
	alloc::string::{String, ToString},
	prelude::*,
};

// https://github.com/keiyoushi/extensions-source/blob/8f70beda06a70f84c79d793367fbdf6b9ea09b5a/src/ja/nicovideoseiga/src/eu/kanade/tachiyomi/extension/ja/nicovideoseiga/NicovideoSeiga.kt#L253
pub fn decrypt_image(key: &str, image: &mut [u8]) -> Result<()> {
	let key = key
		.get(..16)
		.and_then(|hex| u64::from_str_radix(hex, 16).ok())
		.ok_or_else(|| error!("invalid drm hash"))?
		.to_be_bytes();

	// the app interprets the source, so going through the image a byte at a time is slow
	let word_key = u64::from_ne_bytes(key);
	let (words, rest) = image.as_chunks_mut::<8>();
	for word in words {
		*word = (u64::from_ne_bytes(*word) ^ word_key).to_ne_bytes();
	}
	for (byte, key) in rest.iter_mut().zip(key) {
		*byte ^= key;
	}
	Ok(())
}

pub fn parse_chapter_number(s: &str) -> Option<(f32, String)> {
	let rest = s.strip_prefix('第')?;

	// find the end of the chapter number: first non-digit, non-dash
	let mut end = None;
	for (i, c) in rest.char_indices() {
		let is_ascii_digit = c.is_ascii_digit();
		let is_fullwidth_digit = ('０'..='９').contains(&c);
		let is_dash = c == '-';
		if !(is_ascii_digit || is_fullwidth_digit || is_dash) {
			end = Some(i);
			break;
		}
	}
	let end = end.unwrap_or(rest.len());
	let num_str = &rest[..end];

	let ascii_num: String = num_str
		.chars()
		.filter_map(|c| match c {
			'0'..='9' => Some(c),
			'０'..='９' => Some(((c as u32) - 0xFF10 + 0x30) as u8 as char),
			'-' => Some('.'),
			_ => None,
		})
		.collect();

	if ascii_num.is_empty() {
		None
	} else {
		let chapter = ascii_num.parse::<f32>().ok()?;
		// remove the "第...話" or "第... " part, and any following whitespace
		let mut after_marker = &rest[end..];
		if after_marker.starts_with('話') {
			after_marker = &after_marker['話'.len_utf8()..];
			after_marker = after_marker.trim_start();
		} else if after_marker
			.chars()
			.next()
			.is_some_and(|c| c.is_whitespace())
		{
			after_marker = after_marker.trim_start();
		}
		let cleaned_title = after_marker.to_string();
		Some((chapter, cleaned_title))
	}
}

#[cfg(test)]
mod tests {
	use super::{decrypt_image, parse_chapter_number};
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn test_decrypt_image() {
		// a whole word followed by a partial one
		let mut image = *b"\x01\x23\x45\x67\x89\xab\xcd\xef\x01\x23\x00";
		decrypt_image("0123456789abcdef00", &mut image).expect("valid key");
		assert_eq!(image, *b"\0\0\0\0\0\0\0\0\0\0\x45");
		assert!(decrypt_image("0123", &mut image).is_err());
		assert!(decrypt_image("0123456789abcdeg", &mut image).is_err());
	}

	#[aidoku_test]
	fn test_arabic_with_wa() {
		let s = "第5話 恥ずかしい戦いが始まった";
		assert_eq!(
			parse_chapter_number(s),
			Some((5.0, "恥ずかしい戦いが始まった".into()))
		);
	}

	#[aidoku_test]
	fn test_fullwidth_with_wa() {
		let s = "第５話　恥ずかしい戦いが始まった";
		assert_eq!(
			parse_chapter_number(s),
			Some((5.0, "恥ずかしい戦いが始まった".into()))
		);
	}

	#[aidoku_test]
	fn test_arabic_with_space() {
		let s = "第12 テスト";
		assert_eq!(parse_chapter_number(s), Some((12.0, "テスト".into())));
	}

	#[aidoku_test]
	fn test_arabic_no_space() {
		let s = "第1うろろ「かーきーかーくー」";
		assert_eq!(
			parse_chapter_number(s),
			Some((1.0, "うろろ「かーきーかーくー」".into()))
		);
	}

	#[aidoku_test]
	fn test_fullwidth_no_space() {
		let s = "第１２テスト";
		assert_eq!(parse_chapter_number(s), Some((12.0, "テスト".into())));
	}

	#[aidoku_test]
	fn test_no_marker() {
		let s = "【お気に入り10万突破記念】描きおろしイラスト公開！";
		assert_eq!(parse_chapter_number(s), None);
	}
}
