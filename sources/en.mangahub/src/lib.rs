#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, Source,
	alloc::{String, Vec, string::ToString},
	prelude::*,
};
use core::cell::RefCell;
use serde_json::json;

mod api;
mod helpers;
mod home;
mod models;
mod settings;

use api::{BASE_URL, SORTS, SearchParams};
use models::{ChapterData, MangaData, PageNames};

const IMAGE_URL: &str = "https://imgx.mghcdn.com";

struct MangaHub {
	access_key: RefCell<Option<String>>,
}

impl MangaHub {
	fn page_names(&self, manga_key: &str, chapter_key: &str) -> Result<PageNames> {
		let query = format!(
			"{{chapter(x:m01,slug:{},number:{chapter_key}){{pages}}}}",
			json!(manga_key)
		);
		let cached = self
			.access_key
			.borrow()
			.as_deref()
			.map(|key| api::fetch::<ChapterData>(&query, Some(key)));
		let data = match cached {
			Some(Ok(data)) => data,
			// Keys run out; the chapter page issues a new one
			_ => {
				let key = api::access_key(manga_key, chapter_key)?;
				let data = api::fetch(&query, key.as_deref())?;
				*self.access_key.borrow_mut() = key;
				data
			}
		};
		let Some(chapter) = data.chapter else {
			bail!("This chapter is no longer on MangaHub");
		};
		serde_json::from_str(&chapter.pages)
			.map_err(|_| error!("MangaHub sent this chapter's pages in an unknown format"))
	}
}

impl Source for MangaHub {
	fn new() -> Self {
		Self {
			access_key: RefCell::new(None),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut search = SearchParams {
			query: query.unwrap_or_default(),
			..Default::default()
		};
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					if let Some(sort) = SORTS.get(index as usize) {
						search.sort = sort;
					}
				}
				FilterValue::Select { id, value } if id == "genre_match" => {
					search.genre_mode = value;
				}
				FilterValue::MultiSelect {
					included, excluded, ..
				} => {
					search.genres = included;
					search.excluded_genres.extend(excluded);
				}
				_ => {}
			}
		}
		// A searched genre overrides the excluded genres setting
		let genres = &search.genres;
		search.excluded_genres.retain(|id| !genres.contains(id));
		search.page(page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let mut fields = Vec::new();
		if needs_details {
			fields.push("slug,title,image,status,author,artist,genres,description");
		}
		if needs_chapters {
			fields.push("chapters{number,title,date}");
		}
		let query = format!(
			"{{manga(x:m01,slug:{}){{{}}}}}",
			json!(manga.key),
			fields.join(",")
		);
		let Some(mut item) = api::fetch::<MangaData>(&query, None)?.manga else {
			bail!("This series is no longer on MangaHub");
		};

		if needs_chapters {
			manga.chapters = Some(
				item.chapters
					.take()
					.unwrap_or_default()
					.into_iter()
					.rev()
					.map(|chapter| Chapter {
						url: Some(helpers::chapter_url(
							&manga.key,
							&chapter.number.to_string(),
						)),
						..chapter.into()
					})
					.collect(),
			);
		}
		if needs_details {
			manga.copy_from(item.into_details()?);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let pages = self.page_names(&manga.key, &chapter.key)?;
		if pages.names.is_empty() {
			bail!("This chapter has no pages");
		}
		Ok(pages
			.names
			.iter()
			.map(|name| Page {
				content: PageContent::url(format!("{IMAGE_URL}/{}{name}", pages.prefix)),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for MangaHub {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let Some(sort) = SORTS.into_iter().find(|sort| *sort == listing.id) else {
			bail!("Unknown listing");
		};
		SearchParams {
			sort,
			..Default::default()
		}
		.page(page)
	}
}

impl DeepLinkHandler for MangaHub {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		let mut parts = path.split(['/', '?', '#']).filter(|part| !part.is_empty());
		Ok(match (parts.next(), parts.next(), parts.next()) {
			(Some("manga"), Some(slug), _) => Some(DeepLinkResult::Manga { key: slug.into() }),
			(Some("chapter"), Some(slug), Some(chapter)) => {
				chapter
					.strip_prefix("chapter-")
					.map(|number| DeepLinkResult::Chapter {
						manga_key: slug.into(),
						key: number.into(),
					})
			}
			_ => None,
		})
	}
}

register_source!(MangaHub, Home, ListingProvider, DeepLinkHandler);
