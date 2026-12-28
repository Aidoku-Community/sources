#![no_std]
mod helpers;
mod home;
mod models;
mod rsc;
mod settings;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, Page, PageContext, Result, Source,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};
use core::cmp::Reverse;
use helpers::{catalogue, chapters, details, fetch, novels, pages, parse_comic_url, series_url};

const BASE_URL: &str = "https://templecomic.com";
const PAGE_SIZE: usize = 24;

struct TempleScan;

impl Source for TempleScan {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let query = query.map(|query| {
			parse_comic_url(&query).map_or_else(|| query.to_lowercase(), |(key, _)| key)
		});
		let mut sort = 0;
		let mut status = None;
		let mut genres = Vec::new();
		let mut only_novels = false;
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => sort = index,
				FilterValue::Select { id, value } if !value.is_empty() => match id.as_str() {
					"type" => only_novels = true,
					"status" => status = Some(value),
					_ => {}
				},
				FilterValue::MultiSelect { id, included, .. } if id == "genre" => genres = included,
				_ => {}
			}
		}

		if only_novels {
			let mut qs = QueryParameters::new();
			qs.push_encoded("page", Some(&page.to_string()));
			if status.is_some() {
				qs.push("status", status.as_deref());
			}
			match sort {
				1 => qs.push_encoded("sort", Some("created")),
				2 => qs.push_encoded("sort", Some("trending")),
				3 => {
					qs.push_encoded("sort", Some("title"));
					qs.push_encoded("order", Some("asc"));
				}
				_ => {}
			}
			for genre in &genres {
				qs.push("tags", Some(genre));
			}
			let mut novels = novels(&qs)?;
			// The site's page size, with an ad in the 24th place.
			let has_next_page = novels.len() == 23;
			if let Some(query) = query {
				novels.retain(|novel| novel.matches(&query));
			}
			return Ok(MangaPageResult {
				entries: novels.into_iter().map(Into::into).collect(),
				has_next_page,
			});
		}

		// The site sends its whole catalogue and searches, filters and sorts it in the browser.
		let mut comics = catalogue()?;
		if let Some(query) = query {
			comics.extend(novels(&QueryParameters::new())?);
			comics.retain(|comic| comic.matches(&query));
		}
		comics.retain(|comic| {
			(status.is_none() || comic.status == status)
				&& genres
					.iter()
					.all(|genre| comic.tags().any(|tag| tag == genre))
		});
		// Dates are ISO timestamps, so they sort as text.
		match sort {
			1 => comics.sort_unstable_by(|a, b| b.created_at.cmp(&a.created_at)),
			2 => comics.sort_unstable_by_key(|comic| Reverse(comic.total_views)),
			3 => comics.sort_by_cached_key(|comic| comic.title.trim().to_lowercase()),
			_ => comics.sort_unstable_by(|a, b| b.update_chapter.cmp(&a.update_chapter)),
		}

		let start = (page as usize - 1) * PAGE_SIZE;
		let has_next_page = comics.len() > start + PAGE_SIZE;
		Ok(MangaPageResult {
			entries: comics
				.into_iter()
				.skip(start)
				.take(PAGE_SIZE)
				.map(Into::into)
				.collect(),
			has_next_page,
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			manga.copy_from(details(&fetch(&series_url(&manga.key))?)?);
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			manga.chapters = Some(chapters(&manga.key)?);
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		pages(&manga.key, &chapter.key)
	}
}

impl ListingProvider for TempleScan {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let index = match listing.id.as_str() {
			"updated" => 0,
			"created" => 1,
			"views" => 2,
			_ => bail!("Unknown listing"),
		};
		self.get_search_manga_list(
			None,
			page,
			vec![FilterValue::Sort {
				id: "sort".into(),
				index,
				ascending: false,
			}],
		)
	}
}

impl ImageRequestProvider for TempleScan {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

impl DeepLinkHandler for TempleScan {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(
			parse_comic_url(&url).map(|(manga_key, chapter)| match chapter {
				Some(key) => DeepLinkResult::Chapter { manga_key, key },
				None => DeepLinkResult::Manga { key: manga_key },
			}),
		)
	}
}

register_source!(
	TempleScan,
	Home,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler
);
