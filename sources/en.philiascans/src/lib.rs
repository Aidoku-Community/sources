#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, ImageResponse,
	Listing, ListingProvider, Manga, MangaPageResult, Page, PageContext, PageImageProcessor,
	Result, Source,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::{canvas::ImageRef, js::WebView, net::Request, std::send_partial_result},
	prelude::*,
};
use core::cell::RefCell;

mod helpers;
mod home;
mod models;
mod reader;
mod rsc;
mod settings;

use helpers::{BASE_URL, browse_page, fetch, image_request};
use models::{ChapterList, Series};

// Sort indices must match filters.json
const SORTS: [&str; 6] = [
	"recently-updated",
	"added",
	"trending",
	"rating",
	"free",
	"title",
];

struct PhiliaScans {
	// The page the last chapter opened in
	web_view: RefCell<Option<WebView>>,
}

impl Source for PhiliaScans {
	fn new() -> Self {
		Self {
			web_view: RefCell::new(None),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		if query.is_some() {
			qs.push("s", query.as_deref());
		}
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					qs.push("m_orderby", SORTS.get(index as usize).copied());
				}
				FilterValue::Check { id, value: 1 } => {
					qs.push(&id, Some(if id == "free_min" { "5" } else { "1" }));
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => {
					for value in included {
						qs.push(&format!("{id}[]"), Some(&value));
					}
					for value in excluded {
						qs.push(&format!("{id}_exclude[]"), Some(&value));
					}
				}
				FilterValue::Range { id, from, to } => {
					for (end, value) in [("from", from), ("to", to)] {
						if let Some(value) = value {
							qs.push(&format!("{id}_{end}"), Some(&value.to_string()));
						}
					}
				}
				_ => {}
			}
		}
		browse_page(qs, page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let series: Series = fetch(&format!("manga/{}", manga.key))?;
			manga.copy_from(series.into_manga(&manga.key));
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			let hide_locked = settings::hide_locked();
			let list: ChapterList = fetch(&format!("manga/{}/chapters", manga.key))?;
			manga.chapters = Some(
				list.items
					.into_iter()
					.filter(|chapter| !hide_locked || !chapter.locked())
					.map(|chapter| Chapter {
						url: Some(format!("{BASE_URL}/series/{}/{}", manga.key, chapter.slug)),
						..chapter.into()
					})
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		reader::pages(&mut self.web_view.borrow_mut(), &manga.key, &chapter.key)
	}
}

impl ListingProvider for PhiliaScans {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		qs.push("m_orderby", Some(&listing.id));
		browse_page(qs, page)
	}
}

impl ImageRequestProvider for PhiliaScans {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		image_request(&url)
	}
}

impl PageImageProcessor for PhiliaScans {
	fn process_page_image(
		&self,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		let Some(context) = context else {
			return Ok(response.image);
		};
		let (Some(key), Some(position)) = (context.get("key"), context.get("position")) else {
			return Ok(response.image);
		};
		Ok(reader::decrypt(&response.image.data(), key, position)
			.map_or(response.image, |image| ImageRef::new(&image)))
	}
}

impl DeepLinkHandler for PhiliaScans {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url
			.strip_prefix(BASE_URL)
			.and_then(|path| path.strip_prefix("/series/"))
		else {
			return Ok(None);
		};
		let mut parts = path.split(['/', '?', '#']);
		let mut next = || parts.next().filter(|part| !part.is_empty());
		Ok(match (next(), next()) {
			(Some(slug), Some(chapter)) if chapter.starts_with("chapter-") => {
				Some(DeepLinkResult::Chapter {
					manga_key: slug.into(),
					key: chapter.into(),
				})
			}
			(Some(slug), _) => Some(DeepLinkResult::Manga { key: slug.into() }),
			_ => None,
		})
	}
}

register_source!(
	PhiliaScans,
	Home,
	ListingProvider,
	ImageRequestProvider,
	PageImageProcessor,
	DeepLinkHandler
);
