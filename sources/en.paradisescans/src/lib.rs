#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, Source,
	alloc::{String, Vec, string::ToString, vec},
	helpers::{string::PlainText, uri::QueryParameters},
	imports::std::send_partial_result,
	prelude::*,
};

mod helpers;
mod home;
mod models;
mod settings;

use helpers::{BASE_URL, absolute_url, chapters, fetch, listing_params, series_page};
use models::{ReaderChapter, Series};

// Sort indices must match filters.json
const SORTS: [(&str, &str); 5] = [
	("latest_chapter", "desc"),
	("created_at", "desc"),
	("sales", "desc"),
	("rating", "desc"),
	("title", "asc"),
];

struct ParadiseScans;

impl Source for ParadiseScans {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		if query.is_some() {
			qs.push("q", query.as_deref());
		}
		let mut sort = 0;
		let mut levels = settings::content_levels();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => sort = index as usize,
				FilterValue::Check { id, value: 1 } if id == "genre_match" => {
					qs.push(&id, Some("all"));
				}
				FilterValue::Select { id, value } => qs.push(&id, Some(&value)),
				FilterValue::MultiSelect { id, included, .. } if id == "age_ratings" => {
					levels = included;
				}
				FilterValue::MultiSelect { id, included, .. } => {
					qs.push(&id, Some(&included.join(",")));
				}
				_ => {}
			}
		}
		let (field, direction) = SORTS.get(sort).copied().unwrap_or(SORTS[0]);
		qs.push_encoded("sort", Some(field));
		qs.push_encoded("dir", Some(direction));
		series_page(qs, page, &levels)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let series: Series = fetch(&format!("series/{}", manga.key))?;
			manga.copy_from(series.into_details());
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			let hide_locked = settings::hide_locked();
			manga.chapters = Some(
				chapters(&manga.key)?
					.into_iter()
					.rev()
					.map(|chapter| Chapter {
						url: Some(format!(
							"{BASE_URL}/series/{}/chapter/{}",
							manga.key, chapter.number
						)),
						..chapter.into()
					})
					.filter(|chapter: &Chapter| !hide_locked || !chapter.locked)
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let reader: ReaderChapter = fetch(&format!("chapters/{}", chapter.key))?;
		if reader.locked {
			bail!("This chapter is locked; unlock it on the Paradise Scans website to read it");
		}
		// Novel chapters are plain text
		if let Some(text) = reader.content {
			return Ok(vec![Page {
				content: PageContent::text(
					text.lines()
						.filter(|line| !line.trim().is_empty())
						.map(|line| line.escape_markdown())
						.collect::<Vec<_>>()
						.join("\n\n"),
				),
				..Default::default()
			}]);
		}
		Ok(reader
			.images
			.into_iter()
			.map(|image| Page {
				content: PageContent::url(absolute_url(image)),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for ParadiseScans {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let Some(params) = listing_params(&listing.id) else {
			bail!("Unknown listing");
		};
		series_page(params, page, &settings::content_levels())
	}
}

impl DeepLinkHandler for ParadiseScans {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url
			.strip_prefix(BASE_URL)
			.and_then(|path| path.strip_prefix("/series/"))
		else {
			return Ok(None);
		};
		let mut parts = path.split(['/', '?', '#']).filter(|part| !part.is_empty());
		let Some(slug) = parts.next() else {
			return Ok(None);
		};
		if parts.next() == Some("chapter")
			&& let Some(number) = parts.next()
			&& let Some(chapter) = chapters(slug)?
				.into_iter()
				.find(|chapter| chapter.number.to_string() == number)
		{
			return Ok(Some(DeepLinkResult::Chapter {
				manga_key: slug.into(),
				key: chapter.id,
			}));
		}
		Ok(Some(DeepLinkResult::Manga { key: slug.into() }))
	}
}

register_source!(ParadiseScans, Home, ListingProvider, DeepLinkHandler);
