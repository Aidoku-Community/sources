use crate::{
	API_URL, BASE_URL,
	models::{Named, Paginated, Series, SeriesChapter, SeriesId},
	settings,
};
use aidoku::{
	Chapter, ContentRating, MangaPageResult, Result,
	alloc::{String, Vec, string::ToString},
	helpers::uri::encode_uri_component,
	imports::net::Request,
	prelude::*,
	serde::de::DeserializeOwned,
};

const CHAPTER_PAGE_SIZE: usize = 1000;

pub fn fetch<T: DeserializeOwned>(path: &str) -> Result<T> {
	let response = Request::get(format!("{API_URL}{path}"))?.send()?;
	if response.status_code() == 404 {
		bail!("We Tried TLs couldn't find this. It may have been removed.");
	}
	response.get_json_owned()
}

pub fn manga_url(key: &str) -> String {
	format!("{BASE_URL}/series/{key}")
}

// Covers are up to 2 MB, and the site's own cards shrink them this way
pub fn cover_url(url: &str) -> String {
	format!(
		"{BASE_URL}/_next/image?url={}&w=384&q=75",
		encode_uri_component(url)
	)
}

pub fn content_rating(tags: &[Named]) -> ContentRating {
	let has = |names: [&str; 2]| tags.iter().any(|tag| names.contains(&tag.name.as_str()));
	if has(["Adult", "Smut"]) {
		ContentRating::NSFW
	} else if has(["Ecchi", "Mature"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

pub fn browse_page(path: &str, page: i32) -> Result<MangaPageResult> {
	let label_novels = settings::label_novels();
	let result: Paginated<Series> = fetch(path)?;
	Ok(MangaPageResult {
		has_next_page: page < result.meta.last_page,
		entries: result
			.data
			.into_iter()
			.map(|series| series.manga(label_novels))
			.collect(),
	})
}

pub fn chapters(slug: &str) -> Result<Vec<Chapter>> {
	// The chapter lists refuse a slug that starts with a number
	let series = if slug.starts_with(|c: char| c.is_ascii_digit()) {
		fetch::<SeriesId>(&format!("/series/{slug}"))?
			.id
			.to_string()
	} else {
		slug.into()
	};
	let mut chapters: Vec<SeriesChapter> = Vec::new();
	// Chapters still for sale are listed apart
	if settings::show_locked() {
		chapters.extend(fetch::<Paginated<_>>(&format!("/chapters/{series}/paid"))?.data);
	}
	for page in 1.. {
		let result: Paginated<_> = fetch(&format!(
			"/chapters/{series}?page={page}&perPage={CHAPTER_PAGE_SIZE}"
		))?;
		chapters.extend(result.data);
		if page >= result.meta.last_page {
			break;
		}
	}
	Ok(chapters
		.into_iter()
		.map(Chapter::from)
		.map(|chapter| Chapter {
			url: Some(format!("{}/{}", manga_url(slug), chapter.key)),
			..chapter
		})
		.collect())
}
