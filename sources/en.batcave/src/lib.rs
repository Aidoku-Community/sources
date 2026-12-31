#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, HashMap, ImageRequestProvider, Manga,
	MangaPageResult, MangaStatus, Page, PageContent, Result, Source, Viewer, WebLoginHandler,
	alloc::{String, Vec},
	helpers::uri::encode_uri_component,
	imports::{html::Document, js::WebView, net::Request, std::sleep},
	prelude::*,
};

mod discovery;
mod guides;
mod helpers;
mod home;
mod models;
mod parsing;

use models::*;

use crate::helpers::BatCaveHtml;

const BASE_URL: &str = "https://batcave.biz";
const REFERER: &str = "https://batcave.biz/";
const USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) \
                          AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 \
                          Mobile/15E148 Safari/604.1";
const VERIFY_KEY: &str = "verify";
const TRUST_COOKIE_KEY: &str = "__guard_trust";

struct BatCave;

/// The chapters on a series page, newest first as the site lists them.
fn series_chapters(html: &Document, title: &str) -> Result<Vec<Chapter>> {
	let script_data = html
		.select_first(".page__chapters-list > script")
		.and_then(|x| x.data())
		.ok_or(error!("No script data"))?;

	let json_str = script_data
		.strip_prefix("window.__DATA__ = ")
		.and_then(|x| x.strip_suffix(";"))
		.unwrap_or_default();

	let chapter_list = serde_json::from_str::<ChapterList>(json_str)?;

	Ok(chapter_list
		.chapters
		.into_iter()
		.map(|chapter| chapter.into_chapter(chapter_list.news_id, title))
		.collect())
}

/// The `/ComicList/` path segments for the chosen filters, in the site's order.
fn search_segments(filters: Vec<FilterValue>) -> Vec<String> {
	let (mut years, mut publishers, mut genres, mut names) =
		(Vec::new(), Vec::new(), Vec::new(), Vec::new());
	for filter in filters {
		match filter {
			FilterValue::Range { from, to, .. } => {
				if let Some(from) = from {
					years.push(format!("y[from]={}", from));
				}
				if let Some(to) = to {
					years.push(format!("y[to]={}", to));
				}
			}
			FilterValue::MultiSelect {
				id,
				included,
				excluded,
			} => {
				let (segments, key) = match id.as_str() {
					"publisher" => (&mut publishers, "p"),
					"genre" => (&mut genres, "g"),
					_ => continue,
				};
				if !included.is_empty() {
					segments.push(format!("{key}={}", included.join(",")));
				}
				if !excluded.is_empty() {
					segments.push(format!("exc_{key}={}", excluded.join(",")));
				}
			}
			FilterValue::Text { id, value } => {
				let key = match id.as_str() {
					"author" => "w",
					"artist" => "a",
					_ => continue,
				};
				let value = value.trim();
				if !value.is_empty() {
					names.push(format!("{key}={}", encode_uri_component(value)));
				}
			}
			_ => {}
		}
	}
	[years, publishers, genres, names].concat()
}

fn chosen_character(filters: &[FilterValue]) -> Option<String> {
	filters.iter().find_map(|filter| match filter {
		FilterValue::Select { id, value } if id == "character" => discovery::filter_options(id)
			.into_iter()
			.any(|(known, _)| !known.is_empty() && known == *value)
			.then(|| value.clone()),
		_ => None,
	})
}

/// The names in a series page's "Writer: A, B" line, keeping suffixes with names.
fn credits(line: &str, label: &str) -> Option<Vec<String>> {
	let mut names: Vec<String> = Vec::new();
	for name in line.strip_prefix(label)?.split(',').map(str::trim) {
		if matches!(name, "Jr." | "Jr" | "Sr." | "Sr" | "II" | "III" | "IV")
			&& let Some(last) = names.last_mut()
		{
			last.push_str(", ");
			last.push_str(name);
		} else if !name.is_empty() {
			names.push(name.into());
		}
	}
	Some(names).filter(|names| !names.is_empty())
}

impl Source for BatCave {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let query = query.filter(|query| !query.trim().is_empty());
		let starter = filters.iter().find_map(|filter| match filter {
			FilterValue::Select { id, value } if id == "browse" => match value.as_str() {
				"starter" => Some(true),
				"community" => Some(false),
				_ => None,
			},
			_ => None,
		});
		if let Some(starter) = starter {
			return guides::catalog(starter, query.as_deref().map(str::trim), page);
		}
		// A character has its own page, which the site can't combine with filters.
		if query.is_none()
			&& let Some(character) = chosen_character(&filters)
		{
			return discovery::character(&character, page);
		}

		let url = if let Some(query) = query {
			format!(
				"{BASE_URL}/search/{}/page/{page}/",
				encode_uri_component(query)
			)
		} else {
			let filters_vec = search_segments(filters);
			if !filters_vec.is_empty() {
				format!(
					"{BASE_URL}/ComicList/{}/page/{page}/",
					filters_vec.join("/")
				)
			} else {
				format!(
					"{BASE_URL}/comix/{}",
					if page > 1 {
						format!("page/{page}/")
					} else {
						String::new()
					}
				)
			}
		};

		let html = Request::get(&url)?.batcave_html()?;

		let entries = html
			.select("#dle-content > .readed")
			.map(|elements| {
				elements
					.filter_map(|element| discovery::catalog_entry(&element))
					.collect::<Vec<Manga>>()
			})
			.unwrap_or_default();

		let has_next_page = html
			.select_first("div.pagination__pages")
			.and_then(|el| el.children().next_back())
			.map(|child| child.tag_name().as_deref() == Some("a"))
			.unwrap_or_default();

		Ok(MangaPageResult {
			entries,
			has_next_page,
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if guides::reader_key(&manga.key).is_some() {
			return Ok(guides::update_issue(manga, needs_details, needs_chapters));
		}
		if guides::folder_id(&manga.key).is_some() {
			return guides::update_guide(manga, needs_details, needs_chapters);
		}
		manga.viewer = Viewer::LeftToRight;
		let url = format!("{BASE_URL}{}", manga.key);
		let html = Request::get(&url)?.batcave_html()?;

		if needs_details {
			manga.title = html
				.select_first("header h1")
				.and_then(|x| x.text())
				.unwrap_or_default();

			manga.description = html.select_first(".page__text").and_then(|x| x.text());

			manga.cover = html
				.select_first(".page__poster img")
				.and_then(|x| x.attr("abs:src"));

			manga.artists = html
				.select_first("ul > li:has(div:contains(Artist))")
				.and_then(|x| x.text())
				.and_then(|x| credits(&x, "Artist: "));

			manga.authors = html
				.select_first("ul > li:has(div:contains(Writer))")
				.and_then(|x| x.text())
				.and_then(|x| credits(&x, "Writer: "));

			let genres = discovery::filter_options("genre");
			// Guide chips could not be tapped, so they become links under the synopsis.
			let guide_lines = guides::series_guides(&html);
			if !guide_lines.is_empty() {
				let synopsis = manga.description.take().filter(|text| !text.is_empty());
				// Separate paragraphs leave room to tap one link and not its neighbour.
				let section = format!("**In Collections**\n\n{}", guide_lines.join("\n\n"));
				manga.description = Some(match synopsis {
					Some(synopsis) => format!("{synopsis}\n\n{section}"),
					None => section,
				});
			}

			manga.tags = html.select(".page__tags > a").map(|elements| {
				elements
					.filter(|element| {
						element
							.attr("abs:href")
							.is_none_or(|url| guides::folder_id(&url).is_none())
					})
					.map(|element| {
						// The app opens a chip only when it matches a genre filter's
						// name exactly, and the site writes them in lower case.
						element
							.attr("href")
							.and_then(|href| {
								let id = href.split_once("/ComicList/g=")?.1.strip_suffix('/')?;
								genres.iter().find(|(genre, _)| genre == id)
							})
							.map(|(_, name)| name.clone())
							.unwrap_or_else(|| element.text().unwrap_or_default())
					})
					.collect::<Vec<String>>()
			});

			let status_str = html
				.select_first("ul > li:has(div:contains(Release type))")
				.and_then(|x| x.text())
				.unwrap_or_default();

			manga.status = match status_str
				.strip_prefix("Release type: ")
				.unwrap_or_default()
			{
				"Completed" | "Complete" => MangaStatus::Completed,
				"Ongoing" => MangaStatus::Ongoing,
				_ => MangaStatus::Unknown,
			};
		}

		if needs_chapters {
			manga.chapters = Some(series_chapters(&html, &manga.title)?);
		}

		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = format!("{BASE_URL}{}", chapter.key);
		let view = WebView::new();
		view.load(Request::get(&url)?.header("Referer", REFERER).timeout(20.0))?;
		// Read the completed normal reader rather than initial grey placeholders.
		for _ in 0..20 {
			if let Ok(json) = view.eval(include_str!("reader.js"))
				&& let Ok(page_list) = serde_json::from_str::<PageList>(&json)
				&& let Some(urls) = parsing::page_urls(page_list.images, page_list.pages)
			{
				return Ok(urls
					.into_iter()
					.map(|url| Page {
						content: PageContent::url(url),
						..Default::default()
					})
					.collect());
			}
			sleep(1);
		}
		bail!("Reader did not load. Verify BatCave Access in source settings, then retry.")
	}
}

impl WebLoginHandler for BatCave {
	fn handle_web_login(&self, key: String, cookies: HashMap<String, String>) -> Result<bool> {
		Ok(key == VERIFY_KEY && cookies.contains_key(TRUST_COOKIE_KEY))
	}
}

impl ImageRequestProvider for BatCave {
	fn get_image_request(
		&self,
		url: String,
		_context: Option<aidoku::PageContext>,
	) -> Result<Request> {
		if url.contains("batcave.biz") {
			Ok(Request::get(url)?.header("Referer", REFERER))
		} else {
			Ok(Request::get(url)?)
		}
	}
}

impl DeepLinkHandler for BatCave {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		if let Some(key) = url.strip_prefix(BASE_URL).and_then(guides::reader_key) {
			return Ok(Some(DeepLinkResult::Chapter {
				manga_key: key.into(),
				key: key.into(),
			}));
		}
		if let Some((id, name)) = url.strip_prefix(BASE_URL).and_then(guides::guide_link) {
			return Ok(Some(DeepLinkResult::Listing(guides::listing(id, name))));
		}
		Ok(discovery::series_key(&url).map(|key| DeepLinkResult::Manga { key: key.into() }))
	}
}

register_source!(
	BatCave,
	Home,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler,
	WebLoginHandler
);
