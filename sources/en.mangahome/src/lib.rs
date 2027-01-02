#![no_std]

mod helpers;
mod home;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, MangaStatus, Page, PageContent, PageContext, Result,
	Source,
	alloc::{String, Vec, format},
	imports::{js::JsContext, net::Request},
	prelude::*,
};

use helpers::{
	BASE_URL, browse_page, chapter_from_key, chapter_key, content_rating, cover, get_html,
	link_texts, manga_key, manga_url, parse_date, parse_status, search_url,
};

struct MangaHome;

impl Source for MangaHome {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let url = search_url(query.as_deref(), page, &filters);
		Ok(browse_page(&get_html(&url)?))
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
			manga.title = doc
				.select_first(".manga-detail h1")
				.and_then(|title| title.text())
				.ok_or_else(|| error!("Series details not found"))?;
			manga.cover = doc
				.select_first(".detail-cover")
				.and_then(|img| cover(&img));
			manga.status = doc
				.select(".detail-info > p")
				.into_iter()
				.flatten()
				.filter_map(|row| row.text())
				.find(|row| row.starts_with("Status"))
				.as_deref()
				.map_or(MangaStatus::Unknown, parse_status);
			manga.authors = link_texts(&doc, ".detail-info a[href^='/author/']");
			manga.artists = link_texts(&doc, ".detail-info a[href^='/artist/']");
			// The site shortens long summaries here and even more in its other copies.
			manga.description = doc
				.select_first(".manga-detailmiddle p.hide")
				.and_then(|summary| summary.own_text())
				.and_then(|summary| {
					let summary = summary.trim();
					(!summary.is_empty()).then(|| summary.into())
				});
			manga.tags = link_texts(&doc, ".manga-detailmiddle a[href^='/']");
			manga.content_rating = content_rating(manga.tags.as_deref().unwrap_or_default());
			manga.url = Some(url);
		}

		if needs_chapters {
			manga.chapters = doc.select("ul.detail-chlist > li").map(|rows| {
				rows.filter_map(|row| {
					let key = chapter_key(&row.select_first("a")?.attr("href")?)?;
					Some(Chapter {
						title: row
							.select_first(".vol")
							.and_then(|title| title.text())
							.filter(|title| !title.is_empty()),
						date_uploaded: row
							.select_first(".time")
							.and_then(|date| date.text())
							.and_then(|date| parse_date(&date)),
						url: Some(format!("{}/{key}", manga_url(&manga.key))),
						..chapter_from_key(key)
					})
				})
				.collect()
			});
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = format!("{}/{}", manga_url(&manga.key), chapter.key);
		let doc = get_html(&url)?;
		let pages: Vec<Page> = doc
			.select("#viewer img[src]")
			.into_iter()
			.flatten()
			.filter_map(|image| image.attr("src"))
			.map(|src| page(format!("https:{src}")))
			.collect();
		if !pages.is_empty() {
			return Ok(pages);
		}

		// Older chapters look up each page's image when it's shown.
		let scripts = doc
			.select_first("head")
			.and_then(|head| head.html())
			.unwrap_or_default();
		let id = script_number(&scripts, "chapter_id");
		let count = script_number(&scripts, "imagecount");
		let (Some(id), Some(count)) = (id, count) else {
			bail!("Chapter has no readable pages");
		};
		Ok((1..=count)
			.map(|number| page(format!("{url}/chapterfun.ashx?cid={id}&page={number}&key=")))
			.collect())
	}
}

fn page(url: String) -> Page {
	Page {
		content: PageContent::url(url),
		..Default::default()
	}
}

fn script_number(script: &str, name: &str) -> Option<i32> {
	let (_, value) = script.split_once(&format!("var {name}="))?;
	value.split(';').next()?.parse().ok()
}

impl ListingProvider for MangaHome {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let path = match listing.id.as_str() {
			"featured" => format!("feature/{page}.html"),
			"hotyaoi" => format!("latest/yaoi/{page}.html"),
			"latest" | "new" => format!("{}/{page}.html", listing.id),
			"completed" => format!("search?ingenres=Shoujo&is_completed=1&page={page}"),
			"top-shoujo" => format!("shoujo/{page}.html?views_w.za"),
			"top-rated-shoujo" => format!("shoujo/{page}.html?rating.za"),
			"top-yaoi" => format!("yaoi/{page}.html?views_w.za"),
			_ => bail!("Unknown listing: {}", listing.id),
		};
		Ok(browse_page(&get_html(&format!("{BASE_URL}/{path}"))?))
	}
}

impl DeepLinkHandler for MangaHome {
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

impl ImageRequestProvider for MangaHome {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		if !url.contains("/chapterfun.ashx") {
			return Ok(Request::get(url)?);
		}
		// The answer is a script that puts this page's image and the next one's in `d`.
		let script = Request::get(url)?.header("Referer", BASE_URL).string()?;
		let image = JsContext::new().eval(&format!("{script}\nd[0]"))?;
		Ok(Request::get(format!("https:{image}"))?)
	}
}

register_source!(
	MangaHome,
	Home,
	ListingProvider,
	DeepLinkHandler,
	ImageRequestProvider
);
