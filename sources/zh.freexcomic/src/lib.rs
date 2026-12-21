#![no_std]

mod html;
mod net;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, Page, PageContext, Result, Source,
	alloc::{String, Vec},
	imports::{defaults::defaults_get, net::Request},
	prelude::*,
};
use html::Parser as _;
use net::Url;

const BASE_URL: &str = "https://www.jjmhw13.one";

fn base_url() -> String {
	defaults_get::<String>("url").unwrap_or_else(|| BASE_URL.into())
}

struct Freexcomic;

impl Source for Freexcomic {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		match query
			.as_deref()
			.map(str::trim)
			.filter(|query| !query.is_empty())
		{
			Some(_) if page > 1 => Ok(MangaPageResult::default()),
			Some(query) => Ok(Url::Search(query).html()?.manga_list()),
			None => Ok(Url::from_filters(&filters, page).html()?.manga_list()),
		}
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let page = Url::Book(&manga.key).html()?;
		if needs_details {
			page.update_details(&mut manga)?;
		}
		if needs_chapters {
			manga.chapters = Some(page.chapters()?);
		}
		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		Ok(Url::Chapter(&chapter.key).html()?.pages())
	}
}

impl ListingProvider for Freexcomic {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"update" => Ok(Url::Update(page).html()?.manga_list()),
			title => Url::Rank.html()?.rank(title),
		}
	}
}

impl ImageRequestProvider for Freexcomic {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		// Swap www.jjmhw13.one images to the active mirror
		let base_url = base_url();
		let url = match url.find("/static/upload/") {
			Some(path) => format!("{base_url}{}", &url[path..]),
			None => url,
		};
		Ok(Request::get(url)?.header("Referer", &format!("{base_url}/")))
	}
}

impl DeepLinkHandler for Freexcomic {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		// Path only
		let path = url
			.split_once("://")
			.map_or(url.as_str(), |(_, rest)| rest)
			.split_once('/')
			.map_or("", |(_, path)| path);
		let mut parts = path.split(['/', '?', '#']);
		Ok(match (parts.next(), parts.next()) {
			(Some("book"), Some(id)) if !id.is_empty() => {
				Some(DeepLinkResult::Manga { key: id.into() })
			}
			(Some("chapter"), Some(id)) if !id.is_empty() => Url::Chapter(id)
				.html()?
				.book_id()
				.map(|manga_key| DeepLinkResult::Chapter {
					manga_key,
					key: id.into(),
				}),
			_ => None,
		})
	}
}

register_source!(
	Freexcomic,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler
);
