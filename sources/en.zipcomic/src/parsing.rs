extern crate alloc;
use alloc::{format, string::String};

fn valid_slug(value: &str) -> bool {
	!value.is_empty()
		&& value
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub fn valid_image_url(url: &str) -> bool {
	let lower = url.to_ascii_lowercase();
	(url.starts_with("https://") || url.starts_with("http://"))
		&& !lower.contains("placeholder")
		&& !lower.contains("/grey.")
		&& !lower.contains("/gray.")
}

pub fn issue_number(title: &str) -> Option<f32> {
	let lower = title.trim().to_ascii_lowercase();
	let number = lower
		.strip_prefix("issue")?
		.trim()
		.strip_prefix('#')?
		.trim();
	if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
		return None;
	}
	number.parse().ok()
}

pub fn item_url(key: &str) -> Option<String> {
	valid_slug(key).then(|| format!("https://www.zipcomic.com/{key}"))
}

pub fn series_key(url: &str) -> Option<&str> {
	let path = [
		"https://www.zipcomic.com/",
		"https://zipcomic.com/",
		"http://www.zipcomic.com/",
		"http://zipcomic.com/",
	]
	.into_iter()
	.find_map(|base| url.strip_prefix(base))?;
	let key = path.split(['?', '#']).next()?.trim_end_matches('/');
	(valid_slug(key)
		&& !key.contains("-issue-")
		&& !matches!(
			key,
			"search" | "comic-list" | "about" | "contact" | "TOS" | "tos"
		))
	.then_some(key)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn native_reader_and_issue_values_are_validated() {
		assert!(valid_image_url("https://cdn.test/1.jpg?x=a-b_1"));
		for url in [
			"data:image/png;base64,x",
			"javascript:alert(1)",
			"https://cdn.test/grey.png",
			"https://cdn.test/placeholder.jpg",
		] {
			assert!(!valid_image_url(url));
		}
		assert_eq!(issue_number("Issue #1.5"), Some(1.5));
		for title in [
			"Issue #Annual 1",
			"Issue # Full",
			"Issue # TPB",
			"Issue #NaN",
		] {
			assert_eq!(issue_number(title), None);
		}
	}
	#[test]
	fn series_links_are_scoped_to_zipcomic() {
		assert_eq!(
			series_key("https://www.zipcomic.com/guardians-2023/?x=1#issues"),
			Some("guardians-2023")
		);
		for url in [
			"https://evil.test/comic",
			"https://www.zipcomic.com.evil.test/comic",
			"https://www.zipcomic.com/genre/action",
			"https://www.zipcomic.com/comic-issue-1",
			"https://www.zipcomic.com/search",
			"https://www.zipcomic.com/",
		] {
			assert_eq!(series_key(url), None);
		}
	}
	#[test]
	fn keys_cannot_escape_the_source() {
		assert_eq!(
			item_url("series-issue-1").unwrap(),
			"https://www.zipcomic.com/series-issue-1"
		);
		for key in [
			"",
			"../comic",
			"//evil.test",
			"https://evil.test",
			"comic?x=1",
		] {
			assert_eq!(item_url(key), None);
		}
	}
}
