#![no_std]

mod helpers;
mod home;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, MangaStatus, Page, PageContent, PageContext, Result,
	Source,
	alloc::{String, Vec, format, vec},
	imports::net::Request,
	prelude::*,
};

use helpers::{
	BASE_URL, absolute_url, attr, browse_page, chapter_from_link, chapter_key, chapter_manga_key,
	content_rating, description_text, genre_tags, get_html, info, manga_key, parse_status,
	pasted_manga_key, search_url, series_card, viewer,
};

struct MangaPill;

impl Source for MangaPill {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if page == 1
			&& let Some(key) = query.as_deref().and_then(pasted_manga_key)
			&& let Ok(doc) = get_html(&absolute_url(&key))
			&& let Some(entry) = series_card(&doc, key)
		{
			return Ok(MangaPageResult {
				entries: vec![entry],
				has_next_page: false,
			});
		}

		let url = search_url(query.as_deref(), page, &filters);
		Ok(browse_page(&get_html(&url)?, true))
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = absolute_url(&manga.key);
		let doc = get_html(&url)?;

		if needs_details {
			if let Some(title) = doc
				.select_first("div.container h1")
				.and_then(|el| el.text())
				.filter(|s| !s.is_empty())
			{
				manga.title = title;
			} else if manga.title.is_empty() {
				bail!("Series title not found");
			}
			manga.cover = doc
				.select_first("div.container img.lazy, div.container img[data-src]")
				.and_then(|img| {
					attr(&img, "data-src")
						.or_else(|| attr(&img, "src"))
						.filter(|u| !u.starts_with("data:"))
						.map(|u| absolute_url(&u))
				});
			manga.description = doc
				.select_first("p.text--secondary")
				.and_then(|el| el.html().or_else(|| el.text()))
				.and_then(|raw| description_text(&raw));
			manga.status = info(&doc, "Status")
				.as_deref()
				.map_or(MangaStatus::Unknown, parse_status);
			let series_type = info(&doc, "Type");
			let tags = genre_tags(&doc);
			manga.content_rating = content_rating(&tags);
			manga.viewer = viewer(series_type.as_deref(), &tags);
			manga.tags = (!tags.is_empty()).then_some(tags);
			manga.url = Some(url);
		}

		if needs_chapters {
			manga.chapters = Some(
				doc.select("#chapters a[href^='/chapters/']")
					.map(|links| links.filter_map(|a| chapter_from_link(&a)).collect())
					.unwrap_or_default(),
			);
		}

		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let doc = get_html(&absolute_url(&chapter.key))?;
		let images: Vec<_> = doc
			.select("chapter-page img, picture img[data-src]")
			.into_iter()
			.flatten()
			.collect();
		if images.is_empty() {
			bail!("Chapter has no readable pages");
		}
		images
			.into_iter()
			.map(|img| {
				let url = attr(&img, "data-src")
					.or_else(|| attr(&img, "src"))
					.filter(|u| !u.starts_with("data:"))
					.ok_or_else(|| error!("Missing chapter page image"))?;
				Ok(Page {
					content: PageContent::url(absolute_url(&url)),
					..Default::default()
				})
			})
			.collect()
	}
}

impl ListingProvider for MangaPill {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		if page > 1 {
			return Ok(MangaPageResult::default());
		}
		let url = match listing.id.as_str() {
			"chapters" => format!("{BASE_URL}/chapters"),
			"new" => format!("{BASE_URL}/mangas/new"),
			_ => bail!("Unknown listing: {}", listing.id),
		};
		Ok(browse_page(&get_html(&url)?, false))
	}
}

impl DeepLinkHandler for MangaPill {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		if let Some(key) = manga_key(&url) {
			return Ok(Some(DeepLinkResult::Manga { key }));
		}
		if let Some(key) = chapter_key(&url) {
			return Ok(
				chapter_manga_key(&key).map(|manga_key| DeepLinkResult::Chapter { manga_key, key })
			);
		}
		Ok(None)
	}
}

impl ImageRequestProvider for MangaPill {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

register_source!(
	MangaPill,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
