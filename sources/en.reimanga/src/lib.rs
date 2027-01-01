#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, Page, PageContext, Result, Source,
	alloc::{String, Vec},
	helpers::uri::QueryParameters,
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};

mod helpers;
mod home;
mod models;
mod reader;

use helpers::{BASE_URL, api_request, browse, chapters, parse};
use models::SeriesDetails;

// Sort indices must match filters.json
const SORTS: [&str; 5] = ["latest", "newest", "viewed", "scored", "title"];

struct ReiManga;

impl Source for ReiManga {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		if query.is_some() {
			qs.push("search", query.as_deref());
		}
		let mut excluded_genres = Vec::new();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					qs.push_encoded("sort", SORTS.get(index as usize).copied());
				}
				FilterValue::Select { id, value } => qs.push_encoded(&id, Some(&value)),
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => {
					qs.push_encoded(&id, Some(&included.join(",")));
					excluded_genres.extend(excluded);
				}
				_ => {}
			}
		}
		// The site takes excluded tags here too
		if !excluded_genres.is_empty() {
			qs.push_encoded("excludeGenres", Some(&excluded_genres.join(",")));
		}
		browse(qs, page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let id = manga.key.rsplit('-').next().unwrap_or_default();
			let details: SeriesDetails = parse(api_request(&format!("/{id}"))?.send()?)?;
			manga.copy_from(details.manga.into_details());
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			manga.chapters = Some(
				chapters(&manga.key)?
					.into_iter()
					.map(|chapter| {
						let chapter = Chapter::from(chapter);
						Chapter {
							url: Some(format!("{BASE_URL}/manga/{}/{}", manga.key, chapter.key)),
							..chapter
						}
					})
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		reader::page_list(&manga.key, &chapter.key)
	}
}

impl ListingProvider for ReiManga {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		qs.push_encoded("sort", Some(&listing.id));
		browse(qs, page)
	}
}

impl ImageRequestProvider for ReiManga {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		let range = url.split_once('#').map(|(_, range)| range);
		// The app caches images by url, so the range stays on it
		let mut request = Request::get(&url)?.header("Referer", &format!("{BASE_URL}/"));
		if let Some(range) = range {
			request.set_header("Range", range);
		}
		Ok(request)
	}
}

impl DeepLinkHandler for ReiManga {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url
			.strip_prefix(BASE_URL)
			.and_then(|path| path.strip_prefix("/manga/"))
		else {
			return Ok(None);
		};
		let mut parts = path.split(['/', '?', '#']).filter(|part| !part.is_empty());
		let Some(manga_key) = parts.next().map(String::from) else {
			return Ok(None);
		};
		Ok(Some(
			match parts
				.next()
				.filter(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
			{
				Some(key) => DeepLinkResult::Chapter {
					manga_key,
					key: key.into(),
				},
				None => DeepLinkResult::Manga { key: manga_key },
			},
		))
	}
}

register_source!(
	ReiManga,
	Home,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler
);
