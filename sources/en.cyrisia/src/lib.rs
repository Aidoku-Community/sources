#![no_std]
use aidoku::{
	BasicLoginHandler, Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider,
	ImageResponse, Listing, ListingProvider, Manga, MangaPageResult, NotificationHandler, Page,
	PageContent, PageContext, PageImageProcessor, Result, Source,
	alloc::{String, Vec, vec},
	helpers::uri::{decode_uri, encode_uri_component},
	imports::{canvas::ImageRef, net::Request, std::send_partial_result},
	prelude::*,
};
use core::{cell::RefCell, cmp::Reverse};

mod auth;
mod epub;
mod helpers;
mod home;
mod markdown;
mod models;
mod settings;

use epub::{ILLUSTRATIONS, Section};
use helpers::{book_url, chapter_url, normalize};
use markdown::Styles;
use models::{DetailsResponse, Kind, Series};

const BASE_URL: &str = "https://cyrisia.com";
const PAGE_SIZE: usize = 20;

struct Cyrisia {
	// The site has no search request and filters this in the browser
	library: RefCell<Vec<Series>>,
}

impl Cyrisia {
	fn load_library(&self) -> Result<()> {
		if self.library.borrow().is_empty() {
			let mut responses = Request::send_all(helpers::library_requests()?).into_iter();
			*self.library.borrow_mut() = helpers::library(&mut responses)?;
		}
		Ok(())
	}
}

impl Source for Cyrisia {
	fn new() -> Self {
		Self {
			library: RefCell::default(),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut sort = 0;
		let mut kind = None;
		let mut status = String::new();
		let mut included = Vec::new();
		let mut excluded = Vec::new();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => sort = index,
				FilterValue::Select { id, value } => match id.as_str() {
					"type" => kind = Kind::from_id(&value),
					"status" => status = value,
					_ => {}
				},
				// The site looks for both lists in genres and tags together
				FilterValue::MultiSelect {
					included: with,
					excluded: without,
					..
				} => {
					included.extend(with);
					excluded.extend(without);
				}
				_ => {}
			}
		}
		let show_mature = settings::show_mature();
		let hide_mtl = settings::hide_mtl() && !included.iter().any(|label| label == "MTL");
		let query = normalize(&query.unwrap_or_default());

		self.load_library()?;
		let library = self.library.borrow();
		let mut matches: Vec<(u8, &Series)> = library
			.iter()
			.filter(|series| {
				kind.is_none_or(|kind| series.kind == kind)
					&& (status.is_empty() || series.metadata.status == status)
					&& series.is_visible(show_mature, hide_mtl)
					&& included.iter().all(|label| series.metadata.has(label))
					&& !excluded.iter().any(|label| series.metadata.has(label))
			})
			.filter_map(|series| {
				let rank = if query.is_empty() {
					0
				} else {
					series.rank(&query)?
				};
				Some((rank, series))
			})
			.collect();
		// Stable, so ties keep the library's order of popularity
		match sort {
			1 => matches.sort_by(|(_, a), (_, b)| b.rating.total_cmp(&a.rating)),
			2 => matches.sort_by_key(|(_, series)| Reverse(series.week)),
			3 => matches.sort_by_key(|(_, series)| Reverse(series.views)),
			4 => matches.sort_by_key(|(_, series)| Reverse(series.favorites)),
			5 => matches.sort_by_cached_key(|(_, series)| series.name.to_lowercase()),
			6 => matches.sort_by_cached_key(|(_, series)| Reverse(series.name.to_lowercase())),
			7 => matches.sort_by_key(|(_, series)| Reverse(series.updated)),
			8 => matches.sort_by_key(|(_, series)| Reverse(series.count)),
			9 => matches.sort_by_key(|(_, series)| series.count),
			_ => {}
		}
		matches.sort_by_key(|(rank, _)| *rank);

		let label_novels = settings::label_novels();
		let end = page as usize * PAGE_SIZE;
		Ok(MangaPageResult {
			has_next_page: matches.len() > end,
			entries: matches
				.into_iter()
				.skip(end - PAGE_SIZE)
				.take(PAGE_SIZE)
				.map(|(_, series)| series.manga(label_novels))
				.collect(),
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let response: DetailsResponse = Request::get(format!(
				"{BASE_URL}/api/account/catalog/series/{}",
				encode_uri_component(&manga.key)
			))?
			.json_owned()?;
			let Some(details) = response.series else {
				bail!("Cyrisia doesn't list this series");
			};
			manga = Manga {
				key: manga.key,
				chapters: manga.chapters,
				..details.into_manga(settings::label_novels())
			};
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			manga.chapters = Some(helpers::chapters(&manga.key)?);
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let reader = chapter_url(&manga.key, &chapter.key);
		if chapter.key.ends_with(".cbz") {
			return helpers::comic_pages(&manga.key, &chapter.key, &reader);
		}
		if chapter.key.contains(".epub") {
			let illustrated = chapter.key.strip_suffix(ILLUSTRATIONS);
			let (file, section) = Section::from_key(illustrated.unwrap_or(&chapter.key));
			let url = book_url(&manga.key, file);
			let referer = chapter_url(&manga.key, file);
			let pages = if illustrated.is_some() {
				epub::illustrations(&url, &referer, section.as_ref())?
			} else {
				epub::pages(&url, &referer, section.as_ref())?
			};
			if pages.is_empty() {
				bail!("Cyrisia has nothing to show for this chapter");
			}
			return Ok(pages);
		}
		let text = Request::get(&reader)?
			.html()?
			.select_first("#ch-text")
			.map(|content| markdown::parse(&content, &Styles::default()))
			.unwrap_or_default();
		if text.is_empty() {
			bail!("Cyrisia has no text for this chapter");
		}
		// The text reader needs a single text page
		Ok(vec![Page {
			content: PageContent::text(text),
			..Default::default()
		}])
	}
}

impl ListingProvider for Cyrisia {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		self.get_search_manga_list(
			None,
			page,
			vec![FilterValue::Select {
				id: "type".into(),
				value: listing.id,
			}],
		)
	}
}

impl ImageRequestProvider for Cyrisia {
	fn get_image_request(&self, url: String, context: Option<PageContext>) -> Result<Request> {
		let mut request = Request::get(url)?;
		for (name, value) in context.into_iter().flatten() {
			request.set_header(&name, &value);
		}
		Ok(request)
	}
}

impl PageImageProcessor for Cyrisia {
	fn process_page_image(
		&self,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		// Light novel pictures are asked for by range and arrive packed
		if context.is_some_and(|headers| headers.contains_key("Range")) {
			let data = response.image.data();
			if let Some(picture) = epub::unpack(&data, data.len()) {
				return Ok(ImageRef::new(&picture));
			}
		}
		Ok(response.image)
	}
}

impl BasicLoginHandler for Cyrisia {
	fn handle_basic_login(&self, _key: String, username: String, password: String) -> Result<bool> {
		auth::login(&username, &password)
	}
}

impl NotificationHandler for Cyrisia {
	fn handle_notification(&self, notification: String) {
		if notification == "login" && !settings::is_logged_in() {
			let _ = auth::logout();
		}
	}
}

impl DeepLinkHandler for Cyrisia {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		let mut segments = path
			.split(['?', '#'])
			.next()
			.unwrap_or_default()
			.split('/')
			.filter(|segment| !segment.is_empty())
			.map(decode_uri);
		Ok(
			match (segments.next().as_deref(), segments.next(), segments.next()) {
				(Some("series"), Some(key), _) => Some(DeepLinkResult::Manga { key }),
				// The link opens a whole volume, which is many chapters here
				(Some("read"), Some(key), Some(file)) if file.ends_with(".epub") => {
					Some(DeepLinkResult::Manga { key })
				}
				(Some("read"), Some(manga_key), Some(key)) => {
					Some(DeepLinkResult::Chapter { manga_key, key })
				}
				_ => None,
			},
		)
	}
}

register_source!(
	Cyrisia,
	Home,
	ListingProvider,
	ImageRequestProvider,
	PageImageProcessor,
	BasicLoginHandler,
	NotificationHandler,
	DeepLinkHandler
);
