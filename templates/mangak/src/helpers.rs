use crate::models::{ApiResponse, MangaData, SearchItem};
use aidoku::{
	ContentRating, MangaStatus, Result, alloc::String, imports::net::Request, prelude::*,
};

pub const SORTS: [Option<&str>; 10] = [
	None, // Best Match sends no sort, as on the site
	Some("latest"),
	Some("newest"),
	Some("popular"),
	Some("rating"),
	Some("views_today"),
	Some("views_7days"),
	Some("views_30days"),
	Some("views"),
	Some("chapters"),
];

pub fn listing_path(id: &str) -> &'static str {
	match id {
		"trending" => "trending/titles?window=week",
		"popular_updates" => "titles/search?sort=bookmarks&window=today",
		"new" => "titles/search?sort=newest",
		"uncensored" => "titles/search?is_uncensored=true",
		"raw" => "titles/search?is_raw=true",
		_ => "titles/search?sort=latest",
	}
}

// Keep the original slug keys even when the site prefixes both slugs with IDs.
pub fn parse_link(path: &str) -> Option<(&str, Option<&str>)> {
	let path = path.split(['?', '#']).next()?.trim_end_matches('/');
	let mut parts = path.strip_prefix('/')?.split('/');
	let first = parts.next()?;
	let (manga, chapter) = if first == "titles" {
		let manga = parts.next()?.split_once('-')?.1;
		let chapter = match parts.next() {
			Some(part) => Some(part.split_once('-')?.1),
			None => None,
		};
		(manga, chapter)
	} else {
		(first, parts.next())
	};
	if parts.next().is_some() || manga.is_empty() || chapter == Some("") {
		return None;
	}
	Some((manga, chapter))
}

pub fn manga_details(api_url: &str, slug: &str) -> Result<SearchItem> {
	// parse_link strips the query before extracting the slug.
	let response = Request::get(format!("{api_url}/titles/by-slug/{slug}?include=details"))?
		.json_owned::<ApiResponse<MangaData>>()?;
	let manga = response.data.title;
	if !manga.is_valid() || manga.id.trim().is_empty() {
		bail!("Invalid manga details");
	}
	Ok(manga)
}

pub fn content_rating(genres: &[String]) -> ContentRating {
	let has = |wanted: &[&str]| genres.iter().any(|genre| wanted.contains(&genre.as_str()));
	if has(&["Adult", "Hentai", "Mature", "Smut"]) {
		ContentRating::NSFW
	} else if has(&["Ecchi"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

pub fn manga_status(status: Option<String>) -> MangaStatus {
	match status.unwrap_or_default().to_lowercase().as_str() {
		"ongoing" => MangaStatus::Ongoing,
		"completed" => MangaStatus::Completed,
		"hiatus" => MangaStatus::Hiatus,
		"cancelled" | "dropped" => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}
