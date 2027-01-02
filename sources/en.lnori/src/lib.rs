#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, Result, Source,
	alloc::{String, Vec, vec},
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};
use core::{cell::RefCell, cmp::Reverse};

mod book;
mod helpers;
mod home;
mod markdown;
mod models;
mod settings;

use helpers::{chapters, content_rating, title_case, volumes};
use models::Series;

const BASE_URL: &str = "https://lnori.com";
const PAGE_SIZE: usize = 20;

struct LNori {
	// The site's one library page holds every series
	library: RefCell<Vec<Series>>,
}

impl LNori {
	fn load_library(&self) -> Result<()> {
		let mut library = self.library.borrow_mut();
		if library.is_empty() {
			*library = Request::get(format!("{BASE_URL}/library"))?
				.html()?
				.select("#grid .card")
				.into_iter()
				.flatten()
				.filter_map(|card| Series::new(&card))
				.collect();
			if library.is_empty() {
				bail!("LNori's library page lists no series");
			}
		}
		Ok(())
	}
}

impl Source for LNori {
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
		let query = query.unwrap_or_default().to_lowercase();
		let mut author = String::new();
		let mut genres = Vec::new();
		let mut year = String::new();
		let mut sort = 0;
		for filter in filters {
			match filter {
				FilterValue::Text { value, .. } => author = value.to_lowercase(),
				FilterValue::MultiSelect { included, .. } => genres = included,
				FilterValue::Select { value, .. } => year = value,
				FilterValue::Sort { index, .. } => sort = index,
				_ => {}
			}
		}

		self.load_library()?;
		let library = self.library.borrow();
		let mut matches: Vec<&Series> = library
			.iter()
			.filter(|series| {
				let name = series.author.to_lowercase();
				(series.manga.title.to_lowercase().contains(&query) || name.contains(&query))
					&& name.contains(&author)
					&& genres.iter().all(|genre| series.genres.contains(genre))
					&& (year.is_empty() || series.year == year)
			})
			.collect();
		// Stable, so ties keep the library's order of relevance
		match sort {
			1 => matches.sort_by_cached_key(|series| series.manga.title.to_lowercase()),
			2 => matches.sort_by(|a, b| b.year.cmp(&a.year)),
			3 => matches.sort_by_key(|series| Reverse(series.volumes)),
			_ => {}
		}
		let end = page as usize * PAGE_SIZE;
		Ok(MangaPageResult {
			has_next_page: matches.len() > end,
			entries: matches
				.into_iter()
				.skip(end - PAGE_SIZE)
				.take(PAGE_SIZE)
				.map(|series| series.manga.clone())
				.collect(),
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = format!("{BASE_URL}/series/{}", manga.key);
		let html = Request::get(&url)?.html()?;
		let text = |selector: &str| html.select_first(selector)?.text();
		let Some(title) = text(".s-title") else {
			bail!("LNori doesn't list this series");
		};
		let volumes = needs_chapters.then(|| volumes(&html, &manga.key, &title));
		if needs_details {
			let mut tags: Vec<String> = html
				.select(".tags-box.desktop a")
				.into_iter()
				.flatten()
				.filter_map(|tag| Some(title_case(&tag.text()?)))
				.collect();
			tags.sort_unstable();
			manga.title = title;
			manga.cover = html
				.select_first(".cover-wrap img")
				.and_then(|image| image.attr("src"));
			manga.authors = text(".author").map(|author| vec![author]);
			manga.description = html
				.select_first(".description")
				.map(|description| markdown::parse(&description));
			manga.url = Some(url);
			manga.content_rating = content_rating(&tags);
			manga.tags = Some(tags);
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if let Some(volumes) = volumes {
			manga.chapters = Some(chapters(volumes)?);
		}
		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let (key, section) = match chapter.key.split_once('#') {
			Some((key, section)) => (key, Some(section)),
			None => (chapter.key.as_str(), None),
		};
		let html = Request::get(format!("{BASE_URL}/book/{key}"))?.string()?;
		let pages = book::pages(&html, section)?;
		if pages.is_empty() {
			bail!("LNori has nothing to show for this chapter");
		}
		Ok(pages)
	}
}

impl ListingProvider for LNori {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"popular" => self.get_search_manga_list(None, page, Vec::new()),
			_ => bail!("Invalid listing"),
		}
	}
}

impl DeepLinkHandler for LNori {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		let mut segments = path
			.split(['?', '#'])
			.next()
			.unwrap_or_default()
			.split('/')
			.skip(1);
		let kind = segments.next().unwrap_or_default();
		let (Some(id), Some(slug)) = (segments.next(), segments.next()) else {
			return Ok(None);
		};
		let key = format!("{id}/{slug}");
		Ok(match kind {
			"series" => Some(DeepLinkResult::Manga { key }),
			"book" => {
				let data = Request::get(format!("{BASE_URL}/book/{key}"))?
					.html()?
					.select_first("#app-data")
					.and_then(|script| script.data().or_else(|| script.html()))
					.unwrap_or_default();
				let property = |name: &str| {
					data.split_once(&format!(r#""name":"{name}","value":""#))?
						.1
						.split('"')
						.next()
				};
				// The link opens a whole volume, which is many chapters here
				property("series_id")
					.zip(property("series_slug"))
					.map(|(id, slug)| DeepLinkResult::Manga {
						key: format!("{id}/{slug}"),
					})
			}
			_ => None,
		})
	}
}

register_source!(LNori, Home, ListingProvider, DeepLinkHandler);
