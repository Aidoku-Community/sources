use crate::BASE_URL;
use aidoku::{
	alloc::{String, Vec},
	prelude::*,
};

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
