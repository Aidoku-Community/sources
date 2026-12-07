#![no_std]

mod helpers;
mod home;
mod settings;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, MangaStatus, Page, PageContent, PageContext, Result,
	Source,
	alloc::{String, Vec, format, vec},
	helpers::uri::QueryParameters,
	imports::net::{Request, TimeUnit, set_rate_limit},
	prelude::*,
};

use helpers::{
	BASE_URL, absolute_url, authors, browse_page, chapter_from_row, chapter_key, content_rating,
	cover, description_text, genre_tags, get_html, manga_key, page_urls, parse_status,
	pasted_manga_key, script_body, search_url, single_book_card, viewer,
};

struct MangaKatana;

fn chapter_request_url(key: &str) -> String {
	let url = absolute_url(key);
	let server = settings::image_server();
	let trimmed = server.trim();
	if trimmed.is_empty() {
		return url;
	}
	let mut qs = QueryParameters::new();
	qs.push("sv", Some(trimmed));
	let sep = if url.contains('?') { '&' } else { '?' };
	format!("{url}{sep}{qs}")
}

impl Source for MangaKatana {
	fn new() -> Self {
		set_rate_limit(2, 2, TimeUnit::Seconds);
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
			&& let Some(entry) = single_book_card(&doc, Some(key))
		{
			return Ok(MangaPageResult {
				entries: vec![entry],
				has_next_page: false,
			});
		}

		let url = search_url(query.as_deref(), page, &filters);
		let doc = get_html(&url)?;
		let result = browse_page(&doc);
		if result.entries.is_empty()
			&& let Some(entry) = single_book_card(&doc, None)
		{
			return Ok(MangaPageResult {
				entries: vec![entry],
				has_next_page: false,
			});
		}
		Ok(result)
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
			let root = doc
				.select_first("#single_book")
				.ok_or_else(|| error!("Series details not found"))?;
			if let Some(title) = root
				.select_first("h1.heading")
				.and_then(|el| el.text())
				.filter(|s| !s.is_empty())
			{
				manga.title = title;
			} else if manga.title.is_empty() {
				bail!("Series title not found");
			}
			manga.cover = root.select_first("div.cover").as_ref().and_then(cover);
			manga.authors = authors(&root);
			manga.description = description_text(&root);
			manga.status = root
				.select_first(".value.status")
				.and_then(|el| el.text())
				.as_deref()
				.map_or(MangaStatus::Unknown, parse_status);
			let tags = genre_tags(&root);
			manga.content_rating = content_rating(&tags);
			manga.viewer = viewer(&tags);
			manga.tags = (!tags.is_empty()).then_some(tags);
			manga.url = Some(url);
		}

		if needs_chapters {
			manga.chapters = Some(
				doc.select("#single_book .chapters tr, tr:has(.chapter)")
					.map(|rows| {
						rows.filter_map(|row| chapter_from_row(&row, true))
							.collect()
					})
					.unwrap_or_default(),
			);
		}

		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let doc = get_html(&chapter_request_url(&chapter.key))?;
		let urls = doc
			.select("script")
			.and_then(|mut scripts| {
				scripts.find_map(|el| {
					let raw = script_body(&el)?;
					let found = page_urls(&raw);
					(!found.is_empty()).then_some(found)
				})
			})
			.unwrap_or_default();
		if urls.is_empty() {
			bail!("Chapter has no readable pages");
		}
		Ok(urls
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(absolute_url(&url)),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for MangaKatana {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let page = page.max(1);
		let url = match listing.id.as_str() {
			"latest" => format!("{BASE_URL}/page/{page}"),
			"new" if page == 1 => format!("{BASE_URL}/new-manga"),
			"new" => format!("{BASE_URL}/new-manga/page/{page}"),
			_ => bail!("Unknown listing: {}", listing.id),
		};
		Ok(browse_page(&get_html(&url)?))
	}
}

impl DeepLinkHandler for MangaKatana {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		if let Some(key) = manga_key(&url) {
			return Ok(Some(DeepLinkResult::Manga { key }));
		}
		if let Some(key) = chapter_key(&url)
			&& let Some((series, _)) = key.rsplit_once('/')
		{
			return Ok(Some(DeepLinkResult::Chapter {
				manga_key: series.into(),
				key,
			}));
		}
		Ok(None)
	}
}

impl ImageRequestProvider for MangaKatana {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

register_source!(
	MangaKatana,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
