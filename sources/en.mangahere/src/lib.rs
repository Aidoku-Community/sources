#![no_std]

mod helpers;
mod home;
mod reader;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, Page, PageContext, Result, Source,
	alloc::{String, Vec, format, vec},
	imports::net::Request,
	prelude::*,
};

use helpers::{
	BASE_URL, HOME_URL, MOBILE_URL, attr, browse_page, chapter_from_row, chapter_key,
	content_rating, get_html, link_texts, manga_key, manga_url, pasted_manga_key, request,
	search_url, series_card, viewer,
};

struct MangaHere;

impl Source for MangaHere {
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
			&& let Ok(doc) = get_html(&manga_url(&key))
			&& let Some(entry) = series_card(&doc, key)
		{
			return Ok(MangaPageResult {
				entries: vec![entry],
				has_next_page: false,
			});
		}
		Ok(browse_page(&get_html(&search_url(
			query.as_deref(),
			page,
			&filters,
		))?))
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = manga_url(&manga.key);
		let doc = get_html(&url)?;

		if needs_details {
			let card = series_card(&doc, manga.key.clone())
				.ok_or_else(|| error!("Series details not found"))?;
			manga.title = card.title;
			manga.cover = card.cover;
			manga.status = card.status;
			let authors = link_texts(&doc, ".detail-info-right-say a");
			manga.authors = (!authors.is_empty()).then_some(authors);
			manga.description = doc
				.select_first(".fullcontent")
				.and_then(|summary| summary.text())
				.filter(|summary| !summary.is_empty());
			let mut tags = link_texts(&doc, ".detail-info-right-tag-list a");
			tags.sort_unstable();
			tags.dedup();
			manga.content_rating = content_rating(&tags);
			manga.viewer = viewer(&tags);
			manga.tags = (!tags.is_empty()).then_some(tags);
			manga.url = Some(url);
		}

		if needs_chapters {
			manga.chapters = doc.select("ul.detail-main-list > li").map(|rows| {
				rows.filter_map(|row| {
					let mut chapter = chapter_from_row(&row)?;
					chapter.url = Some(format!("{}{}/1.html", manga_url(&manga.key), chapter.key));
					Some(chapter)
				})
				.collect()
			});
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		// The mobile reader prints a whole chapter at once, but is missing for many series.
		let response = request(&format!(
			"{MOBILE_URL}/roll_manga/{}/{}/",
			manga.key, chapter.key
		))?
		.send()?;
		if response.status_code() == 200 {
			let pages: Vec<Page> = response
				.get_html()?
				.select("img[data-original]")
				.map(|images| {
					images
						.map(|image| {
							attr(&image, "data-original")
								.map(|src| reader::page(&src))
								.ok_or_else(|| error!("Chapter has a page without an image"))
						})
						.collect::<Result<_>>()
				})
				.transpose()?
				.unwrap_or_default();
			if !pages.is_empty() {
				return Ok(pages);
			}
		}
		reader::desktop_pages(&format!("{}{}/", manga_url(&manga.key), chapter.key))
	}
}

impl ListingProvider for MangaHere {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let url = match listing.id.as_str() {
			"hot" | "recommended" | "trending" => format!("{HOME_URL}/{}/", listing.id),
			"new" => format!("{BASE_URL}/directory/{page}.htm?news"),
			"latest" => format!("{BASE_URL}/latest/{page}/"),
			"ranking" => format!("{BASE_URL}/ranking/"),
			_ => bail!("Unknown listing: {}", listing.id),
		};
		Ok(browse_page(&get_html(&url)?))
	}
}

impl DeepLinkHandler for MangaHere {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(manga_key) = manga_key(&url) else {
			return Ok(None);
		};
		Ok(Some(match chapter_key(&url) {
			Some(key) => DeepLinkResult::Chapter { manga_key, key },
			None => DeepLinkResult::Manga { key: manga_key },
		}))
	}
}

impl ImageRequestProvider for MangaHere {
	fn get_image_request(&self, url: String, context: Option<PageContext>) -> Result<Request> {
		let image = match context.and_then(|mut context| context.remove("chapter")) {
			Some(chapter_url) => reader::fetch_image_url(&url, &chapter_url)?,
			None => url,
		};
		Ok(Request::get(image)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

register_source!(
	MangaHere,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
