#![no_std]
use aidoku::{
	HomeLayout, Manga, Result, Source,
	alloc::Vec,
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};
use madara::{Impl, Madara, Params, child_theme, helpers, home};

mod models;

use models::ChaptersResponse;

const BASE_URL: &str = "https://www.zinmanga.net";

struct ZinManga;

impl Impl for ZinManga {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			search_manga_selector: "div.c-tabs-item__content, .page-item-detail".into(),
			details_description_selector: "div.summary__content h3:contains(Main Plot) + p".into(),
			..child_theme::params(BASE_URL)
		}
	}

	// The site capitalizes its headings, and the popular one also names the formats it covers.
	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let mut layout = home::parse(params, &helpers::get_html(Request::get(BASE_URL)?)?);
		if layout.components.is_empty() {
			bail!("The home page had no sections");
		}
		for component in &mut layout.components {
			component.title = component
				.title
				.take()
				.map(|title| title.split(" - ").next().unwrap_or_default().to_uppercase());
		}
		Ok(layout)
	}

	// The series page has no chapters; its script loads them from this API.
	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let url = format!("{BASE_URL}{}", manga.key);
			let html = helpers::get_html(Request::get(&url)?)?;
			self.apply_manga_details(params, &mut manga, &html, &url);
		}
		if needs_chapters {
			if needs_details {
				send_partial_result(&manga);
			}
			let slug = manga
				.key
				.trim_end_matches('/')
				.rsplit('/')
				.next()
				.filter(|slug| !slug.is_empty())
				.ok_or(error!("Missing manga slug"))?;
			let mut chapters = Vec::new();
			let mut page = 1;
			loop {
				// 100 is the most the API returns per page.
				let list = helpers::response(Request::get(format!(
					"{BASE_URL}/api/comics/{slug}/chapters?page={page}&per_page=100"
				))?)?
				.get_json_owned::<ChaptersResponse>()?
				.data;
				let done = list.chapters.is_empty() || page >= list.last_page;
				chapters.extend(
					list.chapters
						.into_iter()
						.map(|chapter| chapter.into_chapter(BASE_URL, &manga.key)),
				);
				if done {
					break;
				}
				page += 1;
			}
			manga.chapters = Some(chapters);
		}
		Ok(manga)
	}
}

register_source!(
	Madara<ZinManga>,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
