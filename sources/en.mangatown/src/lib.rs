#![no_std]

mod helpers;
mod home;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, Page, PageContent, PageContext, Result, Source,
	alloc::{String, Vec, format, vec},
	imports::net::Request,
	prelude::*,
};

use helpers::{
	BASE_URL, MOBILE_URL, absolute_url, attr, browse_page, chapter_from_row, chapter_key,
	content_rating, credits, detail_links, get_html, manga_key, manga_url, pasted_manga_key,
	search_url, series_card, viewer,
};

struct MangaTown;

impl Source for MangaTown {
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
			let info = doc
				.select_first(".detail_info")
				.ok_or_else(|| error!("Series details not found"))?;
			manga.authors = credits(&info, "Author");
			manga.artists = credits(&info, "Artist");
			manga.description = info
				.select_first("#show")
				.or_else(|| info.select_first("#hide"))
				.and_then(|summary| summary.own_text())
				.and_then(|summary| {
					let summary = summary.trim();
					(!summary.is_empty()).then(|| summary.into())
				});
			let mut tags = detail_links(&info, "Genre");
			tags.extend(detail_links(&info, "Demographic"));
			tags.sort_unstable();
			tags.dedup();
			manga.content_rating = content_rating(&tags);
			manga.viewer = viewer(
				detail_links(&info, "Type").first().map(String::as_str),
				&tags,
			);
			manga.tags = (!tags.is_empty()).then_some(tags);
			manga.url = Some(url);
		}

		if needs_chapters {
			manga.chapters = doc.select("ul.chapter_list > li").map(|rows| {
				rows.filter_map(|row| {
					let mut chapter = chapter_from_row(&row)?;
					chapter.url = Some(format!("{}{}/", manga_url(&manga.key), chapter.key));
					Some(chapter)
				})
				.collect()
			});
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		// The desktop reader repeats its page menu, so chapters are read from the mobile one.
		let url = format!("{MOBILE_URL}/manga/{}/{}/", manga.key, chapter.key);
		let doc = get_html(&url)?;

		// Webtoons print every image at once; other chapters have one image on each page of the
		// reader, whose file name can't be worked out without opening that page.
		let mut pages: Vec<Page> = doc
			.select("#viewer img.image")
			.map(|images| {
				images
					.map(|image| {
						let src = attr(&image, "src")
							.ok_or_else(|| error!("Chapter has a page without an image"))?;
						Ok(Page {
							content: PageContent::url(absolute_url(&src)),
							..Default::default()
						})
					})
					.collect::<Result<_>>()
			})
			.transpose()?
			.unwrap_or_default();
		if pages.is_empty() {
			pages = doc
				.select_first("#pager select")
				.and_then(|select| select.select("option"))
				.map(|options| {
					options
						.filter_map(|option| attr(&option, "value"))
						.filter(|path| chapter_key(path).as_ref() == Some(&chapter.key))
						.map(|path| {
							let mut context = PageContext::new();
							context.insert("chapter".into(), url.clone());
							Page {
								content: PageContent::url_context(
									format!("{MOBILE_URL}{path}"),
									context,
								),
								..Default::default()
							}
						})
						.collect()
				})
				.unwrap_or_default();
		}
		if pages.is_empty() {
			bail!("Chapter has no readable pages");
		}
		Ok(pages)
	}
}

impl ListingProvider for MangaTown {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		if listing.id == "new" {
			// The desktop list of the same name holds other series than the home row.
			let doc = get_html(&format!("{MOBILE_URL}/new/{page}.html"))?;
			return Ok(browse_page(&doc));
		}
		let (path, sort) = match listing.id.as_str() {
			"views" => ("directory/0-0-0-0-0-0", ""),
			"latest" => ("latest", ""),
			"rating" => ("directory/0-0-0-0-0-0", "?rating.za"),
			"featured" => ("featured", ""),
			"romance" => ("latest/romance", ""),
			"shounen" => ("directory/shounen-0-0-0-0-0", "?last_chapter_time.za"),
			"seinen" => ("directory/seinen-0-0-0-0-0", "?last_chapter_time.za"),
			"shoujo" => ("directory/shoujo-0-0-0-0-0", "?last_chapter_time.za"),
			"josei" => ("directory/josei-0-0-0-0-0", ""),
			"yaoi" => ("directory/yaoi-0-0-0-0-0", ""),
			"shounen_ai" => ("directory/shounen_ai-0-0-0-0-0", ""),
			"hot_total" => ("hot", ""),
			"hot_month" => ("hot", "?mviews.za"),
			"hot_week" => ("hot", "?wviews.za"),
			"hot_today" => ("hot", "?tviews.za"),
			"top_shounen" => ("hot/shounen", ""),
			"top_seinen" => ("hot/seinen", ""),
			"top_shoujo" => ("hot/shoujo", ""),
			"top_yaoi" => ("hot/yaoi", ""),
			_ => bail!("Unknown listing: {}", listing.id),
		};
		Ok(browse_page(&get_html(&format!(
			"{BASE_URL}/{path}/{page}.htm{sort}"
		))?))
	}
}

impl DeepLinkHandler for MangaTown {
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

impl ImageRequestProvider for MangaTown {
	fn get_image_request(&self, url: String, context: Option<PageContext>) -> Result<Request> {
		let referer = context.and_then(|mut context| context.remove("chapter"));
		let image = if referer.is_some() {
			get_html(&url)?
				.select_first("#image")
				.and_then(|image| attr(&image, "src"))
				.map(|src| absolute_url(&src))
				.ok_or_else(|| error!("Page image not found"))?
		} else {
			url
		};
		Ok(Request::get(image)?.header("Referer", referer.as_deref().unwrap_or(BASE_URL)))
	}
}

register_source!(
	MangaTown,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
