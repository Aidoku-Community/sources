#![no_std]

use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, HashMap, Home,
	ImageRequestProvider, Manga, MangaPageResult, MangaStatus, Page, PageContent, Result, Source,
	Viewer, WebLoginHandler,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::encode_uri_component,
	imports::{
		defaults::{DefaultValue, defaults_get, defaults_get_map, defaults_set},
		html::Document,
		js::WebView,
		net::Request,
		std::{current_date, sleep},
	},
	prelude::*,
};
use serde::{Deserialize, Serialize};

mod home;
mod parsing;
mod request_policy;

const BASE_URL: &str = "https://www.zipcomic.com";
const REFERER: &str = "https://www.zipcomic.com/";
const SESSION_KEY: &str = "image_session_v3";

#[derive(Default, Deserialize, Serialize)]
struct BrowserSession {
	user_agent: String,
	cookies: Vec<BrowserCookie>,
}

#[derive(Deserialize, Serialize)]
struct BrowserCookie {
	name: String,
	value: String,
	domain: String,
	path: String,
	expires: Option<i64>,
	secure: bool,
}

impl BrowserCookie {
	fn as_ref(&self) -> request_policy::CookieRef<'_> {
		request_policy::CookieRef {
			name: &self.name,
			value: &self.value,
			domain: &self.domain,
			path: &self.path,
			expires: self.expires,
			secure: self.secure,
		}
	}
}

fn remember_session(view: &WebView) -> Result<()> {
	let session = BrowserSession {
		user_agent: view.eval("navigator.userAgent")?,
		cookies: view
			.get_cookies()?
			.into_iter()
			.filter(|cookie| {
				matches!(
					cookie.domain.trim_start_matches('.'),
					"zipcomic.com" | "www.zipcomic.com"
				)
			})
			.map(|cookie| BrowserCookie {
				name: cookie.name,
				value: cookie.value,
				domain: cookie.domain,
				path: cookie.path,
				expires: cookie.expires_date,
				secure: cookie.is_secure,
			})
			.collect(),
	};
	defaults_set(
		SESSION_KEY,
		DefaultValue::String(serde_json::to_string(&session)?),
	);
	Ok(())
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Info {
	text: String,
	links: Vec<String>,
}

impl Info {
	fn creators(self) -> Vec<String> {
		if self.links.is_empty() && !self.text.is_empty() {
			vec![self.text]
		} else {
			self.links
		}
	}
}

#[derive(Deserialize)]
struct Card {
	key: String,
	title: String,
	cover: Option<String>,
}

impl From<Card> for Manga {
	fn from(card: Card) -> Self {
		Self {
			url: Some(format!("{BASE_URL}/{}", card.key)),
			key: card.key,
			title: card.title,
			cover: card.cover,
			viewer: Viewer::LeftToRight,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
struct Issue {
	key: String,
	title: String,
	number: Option<f32>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Snapshot {
	state: String,
	cards: Vec<Card>,
	genres: Vec<home::Genre>,
	next: bool,
	title: String,
	cover: Option<String>,
	description: Option<String>,
	info: HashMap<String, Info>,
	chapters: Vec<Issue>,
	images: Vec<String>,
	has_details: bool,
	has_chapters: bool,
	has_reader: bool,
}

enum Kind {
	List,
	Series { details: bool, chapters: bool },
	Reader,
}

fn session_request(url: &str) -> Result<Request> {
	let session = defaults_get::<String>(SESSION_KEY)
		.and_then(|value| serde_json::from_str::<BrowserSession>(&value).ok())
		.unwrap_or_default();
	let mut request = Request::get(url)?.header("Referer", REFERER);
	if !session.user_agent.is_empty() {
		request = request.header("User-Agent", &session.user_agent);
	}
	let cookie = request_policy::cookie_header(
		url,
		session.cookies.iter().map(BrowserCookie::as_ref),
		current_date(),
	)
	.or_else(|| {
		let cookies = defaults_get_map("verify")?;
		let value = cookies.get("cf_clearance")?;
		request_policy::cookie_header(
			url,
			[request_policy::CookieRef {
				name: "cf_clearance",
				value,
				domain: ".zipcomic.com",
				path: "/",
				expires: None,
				secure: true,
			}],
			current_date(),
		)
	});
	if let Some(cookie) = cookie {
		request = request.header("Cookie", &cookie);
	}
	Ok(request)
}

// Series and issue data are present in the server HTML (as in Paperback).
// Avoid navigating a full reader and downloading all its images a first time.
fn native_snapshot(url: &str, kind: &Kind) -> Option<Snapshot> {
	if matches!(kind, Kind::List) || defaults_get::<String>(SESSION_KEY).is_none() {
		return None;
	}
	let html: Document = session_request(url).ok()?.timeout(10.0).html().ok()?;
	html.select_first("#main-container")?;
	let mut data = Snapshot {
		state: "ready".into(),
		..Default::default()
	};
	match kind {
		Kind::Reader => {
			data.images = html
				.select("#images img")?
				.map(|image| {
					let url = image.attr("abs:src")?;
					parsing::valid_image_url(&url).then_some(url)
				})
				.collect::<Option<Vec<_>>>()?;
			if data.images.is_empty() {
				return None;
			}
			data.has_reader = true;
		}
		Kind::Series { details, chapters } => {
			data.title = html
				.select_first("h1")
				.and_then(|element| element.text())
				.unwrap_or_default();
			data.cover = html
				.select_first("img[src*='cover']")
				.and_then(|element| element.attr("abs:src"));
			for label in html.select("strong.text-success")? {
				let label_text = label.text()?;
				let name = label_text.trim_end_matches(':').trim().to_lowercase();
				let parent = label.parent()?;
				let text = parent.text().unwrap_or_default();
				let value = text
					.strip_prefix(&label_text)
					.unwrap_or(&text)
					.trim()
					.to_string();
				let links = parent
					.select("a")
					.map(|links| {
						links
							.filter_map(|link| link.text())
							.filter(|text| !text.is_empty())
							.collect()
					})
					.unwrap_or_default();
				data.info.insert(name, Info { text: value, links });
			}
			let description = html
				.select("h1 ~ div.push-10-t:not(:has(strong.text-success))")?
				.filter_map(|element| element.text())
				.filter(|text| !text.trim().is_empty())
				.collect::<Vec<_>>()
				.join("\n\n");
			data.description = (!description.is_empty()).then_some(description);
			data.has_details = !data.title.is_empty() && !data.info.is_empty();
			data.has_chapters = html.select_first("table").is_some();
			if (*details && !data.has_details) || (*chapters && !data.has_chapters) {
				return None;
			}
			if *chapters {
				for row in html.select("table tr")? {
					let Some(link) = row.select_first("a[href*='-issue-']") else {
						continue;
					};
					let href = link.attr("abs:href")?;
					let key = href
						.strip_prefix(REFERER)?
						.trim_end_matches('/')
						.to_string();
					if parsing::item_url(&key).is_none()
						|| data.chapters.iter().any(|issue| issue.key == key)
					{
						continue;
					}
					let title = link.text().unwrap_or_default();
					data.chapters.push(Issue {
						key,
						number: parsing::issue_number(&title),
						title,
					});
				}
			}
		}
		Kind::List => return None,
	}
	Some(data)
}

fn load(url: &str, kind: Kind) -> Result<Snapshot> {
	if let Some(snapshot) = native_snapshot(url, &kind) {
		return Ok(snapshot);
	}
	let view = WebView::new();
	view.load(Request::get(url)?.header("Referer", REFERER).timeout(20.0))?;
	let mut verification = false;
	for _ in 0..25 {
		if let Ok(json) = view.eval(include_str!("snapshot.js"))
			&& let Ok(snapshot) = serde_json::from_str::<Snapshot>(&json)
		{
			verification = snapshot.state == "verification";
			if snapshot.state == "missing" {
				bail!("ZipComic content was not found.");
			}
			let ready = match kind {
				Kind::List => true,
				Kind::Series { details, chapters } => {
					(!details || snapshot.has_details) && (!chapters || snapshot.has_chapters)
				}
				Kind::Reader => snapshot.has_reader && !snapshot.images.is_empty(),
			};
			if snapshot.state == "ready" && ready {
				remember_session(&view)?;
				return Ok(snapshot);
			}
		}
		sleep(1);
	}
	if verification {
		bail!("Open Verify ZipComic Access in source settings, wait for the homepage, then retry.");
	}
	bail!("ZipComic did not finish loading. Verify access in source settings and retry.")
}

struct ZipComic;

impl Source for ZipComic {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		_filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let query = query.unwrap_or_default();
		let url = format!(
			"{BASE_URL}/search?kwd={}&p={}",
			encode_uri_component(query.trim()),
			page.max(1)
		);
		let snapshot = load(&url, Kind::List)?;
		Ok(MangaPageResult {
			entries: snapshot.cards.into_iter().map(Into::into).collect(),
			has_next_page: snapshot.next,
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if !needs_details && !needs_chapters {
			return Ok(manga);
		}
		let url = parsing::item_url(&manga.key).ok_or(error!("Invalid ZipComic series key"))?;
		let mut data = load(
			&url,
			Kind::Series {
				details: needs_details,
				chapters: needs_chapters,
			},
		)?;
		manga.url = Some(url);
		if needs_details {
			manga.title = data.title;
			manga.cover = data.cover;
			let status = data
				.info
				.remove("status")
				.unwrap_or_default()
				.text
				.to_lowercase();
			manga.status = if status.contains("ongoing") {
				MangaStatus::Ongoing
			} else if status.contains("complete") {
				MangaStatus::Completed
			} else {
				MangaStatus::Unknown
			};
			manga.authors = Some(data.info.remove("author").unwrap_or_default().creators());
			manga.artists = Some(
				data.info
					.remove("artis")
					.or_else(|| data.info.remove("artist"))
					.unwrap_or_default()
					.creators(),
			);
			manga.description = parsing::description_with_artists(
				data.description.as_deref(),
				manga.artists.as_deref().unwrap_or_default(),
			);
			let genres = data.info.remove("genre").unwrap_or_default().links;
			manga.content_rating = if genres.iter().any(|tag| tag.eq_ignore_ascii_case("mature")) {
				ContentRating::NSFW
			} else {
				ContentRating::Safe
			};
			manga.tags = Some(genres);
			manga.viewer = Viewer::LeftToRight;
		}
		if needs_chapters {
			// The website table is oldest first. Aidoku expects newest first.
			manga.chapters = Some(
				data.chapters
					.into_iter()
					.rev()
					.map(|issue| Chapter {
						url: Some(format!("{BASE_URL}/{}", issue.key)),
						key: issue.key,
						title: Some(issue.title),
						chapter_number: issue.number,
						language: Some("en".into()),
						..Default::default()
					})
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = parsing::item_url(&chapter.key).ok_or(error!("Invalid ZipComic issue key"))?;
		let snapshot = load(&url, Kind::Reader)?;
		Ok(snapshot
			.images
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(url),
				..Default::default()
			})
			.collect())
	}
}

impl ImageRequestProvider for ZipComic {
	fn get_image_request(
		&self,
		url: String,
		_context: Option<aidoku::PageContext>,
	) -> Result<Request> {
		session_request(&url)
	}
}

impl WebLoginHandler for ZipComic {
	fn handle_web_login(&self, key: String, cookies: HashMap<String, String>) -> Result<bool> {
		Ok(key == "verify" && cookies.contains_key("cf_clearance"))
	}
}

impl DeepLinkHandler for ZipComic {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(parsing::series_key(&url).map(|key| DeepLinkResult::Manga {
			key: key.to_string(),
		}))
	}
}

register_source!(
	ZipComic,
	Home,
	ListingProvider,
	ImageRequestProvider,
	WebLoginHandler,
	DeepLinkHandler
);
