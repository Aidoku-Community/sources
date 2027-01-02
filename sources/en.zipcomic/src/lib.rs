#![no_std]

use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, HashMap,
	ImageRequestProvider, Manga, MangaPageResult, MangaStatus, Page, PageContent, Result, Source,
	Viewer, WebLoginHandler,
	alloc::{String, Vec},
	helpers::uri::encode_uri_component,
	imports::net::Request,
	prelude::*,
};

mod helpers;
mod home;
mod models;
mod parsing;
mod request_policy;

use helpers::{load, session_request};
use models::*;

const BASE_URL: &str = "https://www.zipcomic.com";
const REFERER: &str = "https://www.zipcomic.com/";
const SESSION_KEY: &str = "image_session_v3";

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
						title: Some(issue.title).filter(|title| !title.is_empty()),
						chapter_number: issue.number,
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
		if let Some((series, issue)) = parsing::issue_keys(&url) {
			return Ok(Some(DeepLinkResult::Chapter {
				manga_key: series.into(),
				key: issue.into(),
			}));
		}
		Ok(parsing::series_key(&url).map(|key| DeepLinkResult::Manga { key: key.into() }))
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
