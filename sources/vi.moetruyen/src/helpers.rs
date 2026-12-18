use aidoku::{
	alloc::{string::String, vec::Vec},
	imports::html::{Document, Element},
};

pub fn is_real_page_url(url: &str) -> bool {
	let url = url.trim();
	if url.is_empty() || url.starts_with("data:") {
		return false;
	}

	let path = url.split('?').next().unwrap_or(url);
	!path.ends_with("/0.js") && !path.ends_with("/0.js/")
}

pub fn reader_images(document: &Document) -> Vec<Element> {
	document
		.select("img.page-media")
		.map(|elements| {
			elements
				.filter(|element| {
					let mut parent = element.parent();
					while let Some(current) = parent {
						if current
							.tag_name()
							.is_some_and(|tag| tag.eq_ignore_ascii_case("noscript"))
						{
							return false;
						}
						parent = current.parent();
					}
					true
				})
				.collect()
		})
		.unwrap_or_default()
}

pub fn plain_page_urls(document: &Document) -> Vec<String> {
	reader_images(document)
		.into_iter()
		.filter_map(|element| {
			element
				.attr("abs:data-src")
				.filter(|url| !url.is_empty())
				.or_else(|| element.attr("abs:src"))
		})
		.filter(|url| !url.trim().is_empty() && !url.starts_with("data:"))
		.collect()
}

pub fn get_manga_key(url: &str) -> Option<String> {
	let manga_segment = url
		.split('/')
		.skip_while(|segment| *segment != "manga")
		.nth(1)?;

	Some(manga_segment.into())
}

pub fn get_chapter_key(url: &str) -> Option<String> {
	let chapter_segment = url
		.split('/')
		.skip_while(|segment| *segment != "chapters")
		.nth(1)?;

	Some(chapter_segment.into())
}

pub fn hex_value(byte: u8) -> Option<u8> {
	match byte {
		b'0'..=b'9' => Some(byte - b'0'),
		b'a'..=b'f' => Some(byte - b'a' + 10),
		b'A'..=b'F' => Some(byte - b'A' + 10),
		_ => None,
	}
}

pub fn decode_url_component(value: &str) -> Option<String> {
	let bytes = value.as_bytes();
	let mut decoded = Vec::with_capacity(bytes.len());
	let mut index = 0;

	while index < bytes.len() {
		match bytes[index] {
			b'%' => {
				let high = hex_value(*bytes.get(index + 1)?)?;
				let low = hex_value(*bytes.get(index + 2)?)?;
				decoded.push((high << 4) | low);
				index += 3;
			}
			b'+' => {
				decoded.push(b' ');
				index += 1;
			}
			byte => {
				decoded.push(byte);
				index += 1;
			}
		}
	}

	String::from_utf8(decoded).ok()
}
