#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, Source,
	alloc::{String, Vec, vec},
	prelude::*,
};

mod helpers;
mod home;
mod markdown;
mod models;
mod settings;

const BASE_URL: &str = "https://www.royalroad.com";

struct RoyalRoad;

impl Source for RoyalRoad {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let qs = helpers::search_query(query.as_deref(), page, &filters);
		let html = helpers::fetch(&format!("{BASE_URL}/fictions/search?{qs}"))?;
		Ok(helpers::browse_page(&html))
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let html = helpers::fetch(&helpers::manga_url(&manga.key))?;
		if needs_details {
			manga = Manga {
				chapters: manga.chapters,
				..helpers::details(&html, manga.key)?
			};
		}
		if needs_chapters {
			manga.chapters = Some(helpers::chapters(&html, &manga.key)?);
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let html = helpers::fetch(&helpers::chapter_url(&manga.key, &chapter.key))?;
		Ok(vec![Page {
			content: PageContent::text(helpers::chapter_text(&html)?),
			..Default::default()
		}])
	}
}

impl ListingProvider for RoyalRoad {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let html = helpers::fetch(&format!("{BASE_URL}/fictions/{}?page={page}", listing.id))?;
		Ok(helpers::browse_page(&html))
	}
}

impl DeepLinkHandler for RoyalRoad {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(
			helpers::manga_key(&url).map(|manga_key| match helpers::chapter_key(&url) {
				Some(key) => DeepLinkResult::Chapter { manga_key, key },
				None => DeepLinkResult::Manga { key: manga_key },
			}),
		)
	}
}

register_source!(RoyalRoad, Home, ListingProvider, DeepLinkHandler);
