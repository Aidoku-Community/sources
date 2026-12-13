#![cfg_attr(not(test), no_std)]

mod html;
mod json;
mod net;

use aidoku::imports::std::send_partial_result;
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Manga, MangaPageResult, Page,
	PageContent, Result, Source,
	alloc::{String, Vec},
	prelude::*,
};

use html::RumanhuaDetailsHtml as _;
use json::parse_images_from_html;
use net::{BASE_URL, chapter_url, get_request, manga_url, post_request};

/// 最近更新
const DEFAULT_RANK: &str = "5";

struct Rumanhua;

impl Source for Rumanhua {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		_page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if let Some(query) = query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
			let html = post_request("/s", &[("k", query)])?.html()?;
			return Ok(html::parse_search(&html));
		}

		let mut rank = None;
		let mut sort = None;
		let mut status = None;
		for filter in filters {
			if let FilterValue::Select { id, value } = filter
				&& !value.is_empty()
			{
				match id.as_str() {
					"rank" => rank = Some(value),
					"sort" => sort = Some(value),
					"status" => status = Some(value),
					_ => {}
				}
			}
		}

		// The site can't combine filters, so the first one set wins.
		// 连载 and 完结 are categories on the site (/sort/15, /sort/16).
		let path = match (rank, sort.or(status)) {
			(Some(rank), _) => format!("/rank/{rank}"),
			(None, Some(sort)) => format!("/sort/{sort}"),
			(None, None) => format!("/rank/{DEFAULT_RANK}"),
		};
		let html = get_request(&format!("{BASE_URL}{path}"))?.html()?;
		Ok(html::parse_listing(&html))
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let html = get_request(&manga_url(&manga.key))?.html()?;

		if needs_details {
			html.update_details(&mut manga)?;

			if needs_chapters {
				send_partial_result(&manga);
			} else {
				return Ok(manga);
			}
		}

		if needs_chapters {
			let listed = html.get_listed_chapters(&manga.key);
			let more = json::get_more_chapters(&manga.key)?;
			manga.chapters = Some(html::build_chapters(&manga.key, listed, more));
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = chapter_url(&manga.key, &chapter.key);
		let html_str = get_request(&url)?.string()?;

		Ok(parse_images_from_html(&html_str)?
			.into_iter()
			.map(|img_url| Page {
				content: PageContent::url(img_url),
				..Default::default()
			})
			.collect())
	}
}

impl DeepLinkHandler for Rumanhua {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		html::handle_deep_link(url)
	}
}

register_source!(Rumanhua, DeepLinkHandler);
