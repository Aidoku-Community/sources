use crate::net::parse_path;
use aidoku::{DeepLinkResult, Result, alloc::String};

pub fn handle_deep_link(url: String) -> Result<Option<DeepLinkResult>> {
	Ok(
		parse_path(&url).map(|(manga_key, chapter_key)| match chapter_key {
			Some(key) => DeepLinkResult::Chapter { manga_key, key },
			None => DeepLinkResult::Manga { key: manga_key },
		}),
	)
}
