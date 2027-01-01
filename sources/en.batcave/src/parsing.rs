extern crate alloc;

use alloc::{format, string::String, vec::Vec};

const BASE_URL: &str = "https://batcave.biz";

pub fn page_urls(mut images: Vec<String>, pages: Option<usize>) -> Option<Vec<String>> {
	if let Some(pages) = pages {
		if pages == 0 || images.len() < pages {
			return None;
		}
		// The site sometimes includes an extra trailing image that returns 404.
		images.truncate(pages);
	}
	if images.is_empty() {
		return None;
	}
	let urls: Option<Vec<String>> = images
		.into_iter()
		.map(|image| {
			let value = image.trim();
			let lower = value.to_ascii_lowercase();
			if value.is_empty()
				|| lower.contains("placeholder")
				|| lower.contains("/grey")
				|| lower.contains("/gray")
			{
				None
			} else if value.starts_with("//") {
				Some(format!("https:{value}"))
			} else if value.starts_with("https://") || value.starts_with("http://") {
				Some(value.into())
			} else if value.starts_with('/') {
				Some(format!("{BASE_URL}{value}"))
			} else if value.contains(':') {
				None
			} else {
				Some(format!("{BASE_URL}/{value}"))
			}
		})
		.collect();
	let urls = urls?;
	if urls.len() > 1 && urls.iter().all(|url| url == &urls[0]) {
		return None;
	}
	Some(urls)
}

#[cfg(test)]
mod tests {
	use super::*;
	use alloc::vec;

	#[test]
	fn normalizes_urls_and_trims_only_extra_pages() {
		let images = vec![
			"//img.batcave.biz/1.jpg?s=a-b_1".into(),
			"/uploads/2.jpg".into(),
			"extra.jpg".into(),
		];
		assert_eq!(
			page_urls(images, Some(2)).unwrap(),
			vec![
				"https://img.batcave.biz/1.jpg?s=a-b_1",
				"https://batcave.biz/uploads/2.jpg"
			]
		);
		assert_eq!(
			page_urls(vec!["uploads/1.jpg".into()], None).unwrap()[0],
			"https://batcave.biz/uploads/1.jpg"
		);
	}

	#[test]
	fn rejects_incomplete_placeholder_and_unsafe_pages() {
		assert_eq!(page_urls(vec![], None), None);
		assert_eq!(page_urls(vec!["/1.jpg".into()], Some(2)), None);
		assert_eq!(page_urls(vec!["/1.jpg".into()], Some(0)), None);
		for value in [
			"",
			"data:image/png;base64,x",
			"javascript:alert(1)",
			"/grey.png",
			"/placeholder.jpg",
		] {
			assert_eq!(page_urls(vec![value.into()], None), None);
		}
		assert_eq!(
			page_urls(vec!["/same.jpg".into(), "/same.jpg".into()], None),
			None
		);
	}
}
