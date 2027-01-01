#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, Source,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	prelude::*,
};

mod helpers;
mod home;
mod models;
mod settings;

use helpers::{BASE_URL, comic_page, fetch, listing_params};
use models::{Comic, Reader};

// Sort indices must match filters.json
const SORTS: [&str; 4] = ["latest", "added", "rating", "title"];

struct SpringToons;

impl Source for SpringToons {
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
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					qs.push("sort", SORTS.get(index as usize).copied());
				}
				FilterValue::Select { id, value } => qs.push(&id, Some(&value)),
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => {
					let exclusion = if id == "tag" {
						"excludeTag"
					} else {
						"excludeGenre"
					};
					// The site refuses an empty list
					for (name, values) in [(id.as_str(), included), (exclusion, excluded)] {
						if !values.is_empty() {
							qs.push(name, Some(&values.join(",")));
						}
					}
				}
				FilterValue::Range { id, from, to } => {
					let (min, max) = match id.as_str() {
						"startYear" => ("startYearMin", "startYearMax"),
						"endYear" => ("endYearMin", "endYearMax"),
						_ => ("minChapter", "maxChapter"),
					};
					for (name, value) in [(min, from), (max, to)] {
						if let Some(value) = value {
							qs.push(name, Some(&value.to_string()));
						}
					}
				}
				_ => {}
			}
		}
		comic_page(qs, page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		_needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		// One response carries both the details and every chapter
		let mut comic: Comic = fetch(&format!("comics/{}", manga.key))?;
		if needs_chapters {
			let hide_locked = settings::hide_locked();
			manga.chapters = Some(
				core::mem::take(&mut comic.chapters)
					.into_iter()
					.filter(|chapter| !hide_locked || !chapter.is_premium)
					.map(Into::into)
					.collect(),
			);
		}
		manga.copy_from(comic.into_details());
		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let reader: Reader = fetch(&format!("chapters/{}/pages", chapter.key))?;
		Ok(reader
			.pages
			.into_iter()
			.map(|page| Page {
				content: PageContent::url(page.url),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for SpringToons {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let Some(params) = listing_params(&listing.id) else {
			bail!("Unknown listing");
		};
		comic_page(params, page)
	}
}

impl DeepLinkHandler for SpringToons {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		let mut parts = path.split(['/', '?', '#']).filter(|part| !part.is_empty());
		Ok(match (parts.next(), parts.next()) {
			(Some("series"), Some(slug)) => Some(DeepLinkResult::Manga { key: slug.into() }),
			// Chapter slugs are the series slug, `-chapter-` and the number
			(Some("series-read"), Some(slug)) => {
				slug.rsplit_once("-chapter-")
					.map(|(series, _)| DeepLinkResult::Chapter {
						manga_key: series.into(),
						key: slug.into(),
					})
			}
			_ => None,
		})
	}
}

register_source!(SpringToons, Home, ListingProvider, DeepLinkHandler);
