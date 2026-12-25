#![no_std]
mod api;
mod home;
mod models;
mod settings;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, Page, PageContent, PageContext, Result, Source,
	alloc::{String, Vec, vec},
	imports::net::Request,
	prelude::*,
};
use api::{BASE_URL, Path, SORTS, SearchParams, detail, parse_path, reader};
use models::{chapter_list, id};

struct BaeToon;

impl Source for BaeToon {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if let Some(Path::Series(key)) = query.as_deref().and_then(parse_path)
			&& let Ok(found) = detail(key)
		{
			let Manga {
				key,
				title,
				cover,
				status,
				content_rating,
				..
			} = found.into();
			return Ok(MangaPageResult {
				entries: vec![Manga {
					key,
					title,
					cover,
					status,
					content_rating,
					..Default::default()
				}],
				has_next_page: false,
			});
		}

		let mut search = SearchParams::new(query);
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					if let Some(sort) = SORTS.get(index as usize) {
						search.sort = sort;
					}
				}
				FilterValue::Select { id, value } if id == "tag" && !value.is_empty() => {
					search.tag = Some(value);
				}
				FilterValue::Text { id, value } => match id.as_str() {
					"author" | "artist" => search.author = Some(value),
					"keywords" => search.keywords = Some(value),
					_ => {}
				},
				_ => {}
			}
		}
		// A genre selected in search overrides its exclusion in settings.
		if let Some(tag) = &search.tag {
			search.exclusions.tags.retain(|excluded| excluded != tag);
		}

		search.page(page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let mut detail = detail(&manga.key)?;
		let chapters = core::mem::take(&mut detail.chapters);
		if needs_details {
			manga.copy_from(detail.into());
		}
		if needs_chapters {
			manga.chapters = Some(chapter_list(
				chapters,
				&settings::blocked_sources(),
				&settings::deduplication(),
			));
		}
		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let pages = reader(&chapter.key)?.pages;
		if pages.is_empty() || pages.iter().any(|url| url.trim().is_empty()) {
			bail!("This chapter has missing pages");
		}
		Ok(pages
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(url),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for BaeToon {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let Some(sort) = SORTS.iter().find(|sort| **sort == listing.id) else {
			bail!("Unknown listing");
		};
		SearchParams::sorted(sort).page(page)
	}
}

impl ImageRequestProvider for BaeToon {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

impl DeepLinkHandler for BaeToon {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(match parse_path(&url) {
			Some(Path::Series(key)) => Some(DeepLinkResult::Manga { key: key.into() }),
			Some(Path::Chapter(key)) => {
				let reader = reader(key)?;
				id(&reader.series_href).map(|manga_key| DeepLinkResult::Chapter {
					manga_key: manga_key.into(),
					key: key.into(),
				})
			}
			None => None,
		})
	}
}

register_source!(
	BaeToon,
	Home,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler
);
