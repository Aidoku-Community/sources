use crate::net::BASE_URL;
use aidoku::{
	alloc::{String, string::ToString},
	prelude::format,
};

/// still pages
const RESERVED: &[&str] = &["sort", "rank", "static"];

pub fn manga_url(manga_key: &str) -> String {
	format!("{BASE_URL}/{manga_key}/")
}

pub fn chapter_url(manga_key: &str, chapter_key: &str) -> String {
	format!("{BASE_URL}/{manga_key}/{chapter_key}.html")
}

fn is_id(segment: &str) -> bool {
	!segment.is_empty()
		&& segment.chars().all(|c| c.is_ascii_alphanumeric())
		&& !RESERVED.contains(&segment)
}

pub fn parse_path(url: &str) -> Option<(String, Option<String>)> {
	let path = match url.find("://") {
		Some(idx) => {
			let after_scheme = &url[idx + 3..];
			&after_scheme[after_scheme.find('/').unwrap_or(after_scheme.len())..]
		}
		None => url,
	};
	let path = path.split(['?', '#']).next().unwrap_or_default();
	let mut segments = path.split('/').filter(|s| !s.is_empty());

	let manga_key = segments.next().filter(|s| is_id(s))?;
	let chapter_key = segments
		.next()
		.and_then(|s| s.strip_suffix(".html"))
		.filter(|s| is_id(s))
		.map(ToString::to_string);
	Some((manga_key.to_string(), chapter_key))
}

pub fn extract_chapter_number(title: &str) -> Option<f32> {
	let mut num_str = String::new();
	let mut found_digit = false;
	for c in title.chars() {
		if c.is_ascii_digit() || (c == '.' && found_digit && !num_str.contains('.')) {
			num_str.push(c);
			found_digit = true;
		} else if found_digit {
			break;
		}
	}
	num_str.parse::<f32>().ok()
}
