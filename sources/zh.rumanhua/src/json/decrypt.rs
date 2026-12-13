//! Chapter scripts unpack to var __c0rst96="<base64>"
//! all2.js base64-decodes it, XORs with a key made/picked by .readerContainer[data-id],
//! and base64-decodes the result into a JSON array of image URLs

use aidoku::{
	Result,
	alloc::{String, Vec},
	error,
	imports::html::Html,
};
use base64::{
	Engine as _, alphabet,
	engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};

const KEYS: [&[u8]; 10] = [
	b"smkhy258",
	b"smkd95fv",
	b"md496952",
	b"cdcsdwq",
	b"vbfsa256",
	b"cawf151c",
	b"cd56cvda",
	b"8kihnt9",
	b"dso15tlo",
	b"5ko6plhy",
];

const BASE64: GeneralPurpose = GeneralPurpose::new(
	&alphabet::STANDARD,
	GeneralPurposeConfig::new()
		.with_decode_padding_mode(DecodePaddingMode::Indifferent)
		.with_decode_allow_trailing_bits(true),
);

fn read_quoted(s: &str) -> Option<(String, &str)> {
	let mut out = String::new();
	let mut chars = s.char_indices();
	while let Some((i, c)) = chars.next() {
		match c {
			'\\' => out.push(chars.next()?.1),
			'\'' => return Some((out, &s[i + 1..])),
			_ => out.push(c),
		}
	}
	None
}

fn read_number(s: &str) -> Option<(usize, &str)> {
	let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
	Some((s[..end].parse().ok()?, &s[end..]))
}

/// Reverses the packer's e(c): base-radix digits 0-9, a-z, then A-Z.
fn decode_word(word: &str, radix: usize) -> Option<usize> {
	let mut n: usize = 0;
	for c in word.bytes() {
		let d = match c {
			b'0'..=b'9' => c - b'0',
			b'a'..=b'z' => c - b'a' + 10,
			b'A'..=b'Z' => c - 29,
			_ => return None,
		} as usize;
		if d >= radix {
			return None;
		}
		n = n.checked_mul(radix)?.checked_add(d)?;
	}
	Some(n)
}

fn unpack(packed: &str) -> Option<String> {
	let start = packed.find("return p}('")? + "return p}('".len();
	let (payload, rest) = read_quoted(&packed[start..])?;
	let (radix, rest) = read_number(rest.strip_prefix(',')?)?;
	let (_count, rest) = read_number(rest.strip_prefix(',')?)?;
	let (keywords, _) = read_quoted(rest.strip_prefix(",'")?)?;
	let keywords: Vec<&str> = keywords.split('|').collect();

	let mut out = String::with_capacity(payload.len() * 2);
	let mut word = String::new();
	let flush = |word: &mut String, out: &mut String| {
		if word.is_empty() {
			return;
		}
		match decode_word(word, radix)
			.and_then(|n| keywords.get(n))
			.filter(|k| !k.is_empty())
		{
			Some(k) => out.push_str(k),
			None => out.push_str(word),
		}
		word.clear();
	};
	for c in payload.chars() {
		if c.is_ascii_alphanumeric() || c == '_' {
			word.push(c);
		} else {
			flush(&mut word, &mut out);
			out.push(c);
		}
	}
	flush(&mut word, &mut out);
	Some(out)
}

pub fn parse_images_from_html(html_str: &str) -> Result<Vec<String>> {
	let key_index: usize = Html::parse(html_str)?
		.select_first(".readerContainer")
		.and_then(|el| el.attr("data-id"))
		.and_then(|id| id.trim().parse().ok())
		.unwrap_or(0);
	let key = KEYS
		.get(key_index)
		.ok_or_else(|| error!("Unknown image key index {key_index}"))?;

	let packed_start = html_str
		.find("eval(function(p,a,c,k,e,")
		.ok_or_else(|| error!("No image data on this page"))?;
	let unpacked =
		unpack(&html_str[packed_start..]).ok_or_else(|| error!("Could not unpack image data"))?;
	// The unpacked script is just `var __c0rst96="...";`
	let encoded = unpacked
		.find('"')
		.zip(unpacked.rfind('"'))
		.filter(|(start, end)| start < end)
		.map(|(start, end)| &unpacked[start + 1..end])
		.ok_or_else(|| error!("No image data in unpacked script"))?;

	let mut data = BASE64
		.decode(encoded.trim())
		.map_err(|e| error!("Image data base64: {e:?}"))?;
	for (i, b) in data.iter_mut().enumerate() {
		*b ^= key[i % key.len()];
	}
	let json = BASE64
		.decode(data.trim_ascii())
		.map_err(|e| error!("Image list base64: {e:?}"))?;
	serde_json::from_slice(&json).map_err(|e| error!("Image list JSON: {e:?}"))
}
