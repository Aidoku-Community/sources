use crate::{
	Params,
	helpers::{
		chapter_date, chapter_parts, content_rating, fetch, livewire_path, manga_from_cover_link,
		names, status, tags, viewer,
	},
	home::{Feed, Layout, Section, parse_home_livewire},
	models::{LivewireResponse, ReaderPage},
	settings,
};
use aidoku::{
	Chapter, DeepLinkResult, FilterValue, HomeLayout, Manga, MangaPageResult, Page, PageContent,
	Result,
	alloc::{String, Vec, string::ToString, vec},
	helpers::{string::PlainText, uri::QueryParameters},
	imports::{
		html::{Document, Element, Html},
		net::Request,
	},
	prelude::*,
};
use serde_json::json;

const SORTS: [&str; 6] = [
	"",
	"latest",
	"oldest",
	"popular",
	"most_viewed",
	"most_rated",
];

pub trait ImplLivewire {
	fn new() -> Self;

	fn params(&self) -> Params;

	fn get_search_manga_list(
		&self,
		params: &Params,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if let Some(query) = &query {
			let key = livewire_path(query, &params.base_url);
			if key.starts_with("/series/") {
				let html = fetch(&format!("{}{key}", params.base_url))?.get_html()?;
				if let Some(title) = title(&html) {
					return Ok(MangaPageResult {
						entries: vec![Manga {
							cover: cover(&html),
							key,
							title,
							..Default::default()
						}],
						has_next_page: false,
					});
				}
			}
		}

		let mut qs = QueryParameters::new();
		if query.is_some() {
			qs.push("title", query.as_deref());
		}
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					if let Some(sort) = SORTS.get(index as usize).filter(|sort| !sort.is_empty()) {
						qs.push("sort", Some(sort));
					}
				}
				FilterValue::Select { id, value } if !value.is_empty() => {
					qs.push(&id, Some(&value));
				}
				_ => {}
			}
		}
		if page > 1 {
			qs.push("page", Some(&page.to_string()));
		}
		let html = fetch(&format!("{}/search?{qs}", params.base_url))?.get_html()?;
		Ok(MangaPageResult {
			entries: html
				.select("main#main-content a[href*='/series/']")
				.into_iter()
				.flatten()
				.filter_map(|link| manga_from_cover_link(&link, &params.base_url))
				.collect(),
			has_next_page: html.select_first("a[rel=next]").is_some(),
		})
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = format!("{}{}", params.base_url, manga.key);
		let html = fetch(&url)?.get_html()?;
		if needs_details {
			let Some(title) = title(&html) else {
				bail!("Series not found");
			};
			manga.title = title;
			manga.cover = cover(&html).or(manga.cover);
			let paragraphs: Vec<String> = html
				.select("#expand_content p")
				.into_iter()
				.flatten()
				.filter_map(|paragraph| paragraph.text())
				.filter(|paragraph| !paragraph.is_empty())
				.map(|paragraph| paragraph.escape_markdown())
				.collect();
			manga.description = (!paragraphs.is_empty()).then(|| paragraphs.join("\n\n"));
			let facts = facts(&html);
			manga.authors = people(&facts, "Author");
			manga.artists = people(&facts, "Artist");
			manga.status = fact(&facts, "Status")
				.map(|state| status(&state))
				.unwrap_or_default();
			manga.viewer = fact(&facts, "Format")
				.map(|format| viewer(&format))
				.unwrap_or_default();
			let tags = tags(
				html.select("a[href*='/genres/']")
					.into_iter()
					.flatten()
					.filter_map(|link| link.text()),
			);
			manga.content_rating = content_rating(tags.iter().map(String::as_str));
			manga.tags = (!tags.is_empty()).then_some(tags);
			manga.url = Some(url);
		}

		if needs_chapters {
			let show_locked = settings::show_locked();
			manga.chapters = html.select("#chapters > div").map(|rows| {
				rows.filter_map(|row| {
					let locked = row.select_first("img[alt=Coin]").is_some();
					if locked && !show_locked {
						return None;
					}
					let link = row.select_first("a[href*='/read/']")?;
					let key = livewire_path(&link.attr("href")?, &params.base_url);
					let (chapter_number, title) = chapter_parts(&link.attr("title")?);
					Some(Chapter {
						url: Some(format!("{}{key}", params.base_url)),
						key,
						title,
						chapter_number,
						// The coin price is a span.text-xs
						date_uploaded: row
							.select_first("div.text-xs")
							.and_then(|date| date.text())
							.and_then(|date| chapter_date(&date)),
						locked,
						..Default::default()
					})
				})
				.collect()
			});
		}

		Ok(manga)
	}

	// The reader keeps its pages as JSON inside a JavaScript string
	fn get_page_list(&self, params: &Params, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let html = fetch(&format!("{}{}", params.base_url, chapter.key))?.get_html()?;
		let script = html
			.select_first("[x-data^=immersiveReader]")
			.and_then(|reader| reader.attr("x-data"))
			.unwrap_or_default();
		let pages: Vec<ReaderPage> = match script
			.split_once("JSON.parse('")
			.and_then(|(_, rest)| rest.split_once("')"))
		{
			Some((encoded, _)) => {
				let json: String = serde_json::from_str(&format!("\"{encoded}\""))?;
				serde_json::from_str(&json)?
			}
			None => Vec::new(),
		};
		if pages.is_empty() {
			bail!("Log in via WebView and purchase this chapter to read");
		}
		Ok(pages
			.into_iter()
			.map(|page| Page {
				content: PageContent::url(page.path),
				..Default::default()
			})
			.collect())
	}

	// Tab rows are Livewire calls, refused (419) without the page's session
	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let response = fetch(&params.base_url)?;
		// Repeated Set-Cookie headers are joined with ", ", like the expiry dates
		let cookie = response.get_header("Set-Cookie").map(|header| {
			header
				.split(", ")
				.filter_map(|cookie| cookie.split(';').next())
				.filter(|pair| {
					pair.split_once('=')
						.is_some_and(|(name, _)| !name.contains(' '))
				})
				.collect::<Vec<_>>()
				.join("; ")
		});
		let html = response.get_html()?;
		let show_adult = settings::show_adult();
		let show_locked = settings::show_locked();
		let sections: Vec<Section> = params
			.home_rows
			.iter()
			.filter(|(_, feed, _)| show_adult || !matches!(feed, Feed::Tab("adult")))
			.map(|&(title, feed, layout)| match (feed, layout) {
				// The home's list is mostly coin chapters; the free tab fills the row
				(Feed::Heading, Layout::Chapters) if !show_locked => {
					(title, Feed::Tab("free"), layout)
				}
				_ => (title, feed, layout),
			})
			.collect();
		let snapshot = html
			.select_first("main#main-content > div")
			.and_then(|component| component.attr("wire:snapshot"));
		let update = html
			.select_first("script[data-update-uri]")
			.and_then(|script| Some((script.attr("data-update-uri")?, script.attr("data-csrf")?)));
		let mut tabs = Vec::new();
		if let (Some(snapshot), Some((uri, token))) = (snapshot, update) {
			let mut requests = Vec::new();
			for (_, feed, _) in &sections {
				let Feed::Tab(kind) = feed else {
					continue;
				};
				let body = json!({
					"_token": token,
					"components": [{
						"snapshot": snapshot,
						"updates": {},
						"calls": [{"method": "switchType", "params": [kind], "metadata": {}}],
					}],
				});
				let mut request = Request::post(&uri)?
					.header("Content-Type", "application/json")
					.header("X-Livewire", "1")
					.body(body.to_string());
				if let Some(cookie) = &cookie {
					request = request.header("Cookie", cookie.as_str());
				}
				requests.push(request);
			}
			tabs = Request::send_all(requests)
				.into_iter()
				.map(|response| {
					let response = response.ok()?;
					if !(200..300).contains(&response.status_code()) {
						return None;
					}
					let update: LivewireResponse = response.get_json_owned().ok()?;
					let component = update.components.into_iter().next()?;
					Html::parse_fragment_with_url(component.effects.html, &params.base_url).ok()
				})
				.collect();
		}
		Ok(parse_home_livewire(params, &html, &sections, tabs))
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		let key = livewire_path(&url, &params.base_url);
		if key.starts_with("/series/") {
			return Ok(Some(DeepLinkResult::Manga { key }));
		}
		if !key.starts_with("/read/") {
			return Ok(None);
		}
		let html = fetch(&format!("{}{key}", params.base_url))?.get_html()?;
		Ok(html
			.select_first("a[href*='/series/']")
			.and_then(|link| link.attr("href"))
			.map(|href| DeepLinkResult::Chapter {
				manga_key: livewire_path(&href, &params.base_url),
				key,
			}))
	}
}

fn title(html: &Document) -> Option<String> {
	html.select_first("h1")?
		.text()
		.filter(|title| !title.is_empty())
}

fn cover(html: &Document) -> Option<String> {
	html.select_first("meta[property='og:image']")?
		.attr("content")
}

// The runner cannot walk siblings, so pair each term with the next child
fn facts(html: &Document) -> Vec<(String, Element)> {
	let mut facts = Vec::new();
	let mut term = None;
	for child in html
		.select_first("[data-testid=series-facts] dl")
		.map(|list| list.children())
		.into_iter()
		.flatten()
	{
		match child.tag_name().as_deref() {
			Some("dt") => term = child.text(),
			Some("dd") => {
				if let Some(term) = term.take() {
					facts.push((term, child));
				}
			}
			_ => {}
		}
	}
	facts
}

fn fact(facts: &[(String, Element)], label: &str) -> Option<String> {
	facts
		.iter()
		.find(|(term, _)| term == label)?
		.1
		.text()
		.filter(|text| !text.is_empty())
}

// "Authors" lists one link per person
fn people(facts: &[(String, Element)], role: &str) -> Option<Vec<String>> {
	let (_, people) = facts.iter().find(|(term, _)| {
		term.strip_prefix(role)
			.is_some_and(|rest| rest.is_empty() || rest == "s")
	})?;
	let people: Vec<String> = people
		.select("a")
		.into_iter()
		.flatten()
		.filter_map(|person| person.text())
		.collect();
	names(&people.join(","))
}
