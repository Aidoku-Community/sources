#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, Result, Source,
	alloc::{String, Vec},
	helpers::uri::QueryParameters,
	imports::net::Request,
	prelude::*,
};

mod helpers;
mod models;

const BASE_URL: &str = "https://a.zazaza.me";

struct ZazaZa;

impl Source for ZazaZa {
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
					let sort = match index {
						0 => "RATING",
						1 => "NAME",
						2 => "YEAR",
						3 => "POPULARITY",
						4 => "USER_RATING",
						5 => "DATE_CREATE",
						6 => "DATE_UPDATE",
						_ => continue,
					};
					qs.push_encoded("sortType", Some(sort));
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => {
					let (include, exclude) = match id.as_str() {
						"productionStatus" => {
							("includeProductionStatuses", "excludeProductionStatuses")
						}
						"translationStatus" => {
							("includeTranslationStatuses", "excludeTranslationStatuses")
						}
						"searchFilters" => ("includeSearchFilter", "excludeSearchFilter"),
						_ => ("includeElementIds", "excludeElementIds"),
					};
					for value in included {
						qs.push(include, Some(&value));
					}
					for value in excluded {
						qs.push(exclude, Some(&value));
					}
				}
				FilterValue::Text { value, .. } => {
					let Some(id) = helpers::find_person_id(&value)? else {
						return Ok(MangaPageResult::default());
					};
					qs.push("includePersonsIds", Some(&id));
				}
				FilterValue::Range { from, to, .. } => {
					let years = format!("{},{}", from.unwrap_or(1950.0), to.unwrap_or(2100.0));
					qs.push("years", Some(&years));
				}
				_ => {}
			}
		}

		helpers::search(qs, page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let html = Request::get(format!("{BASE_URL}/{}", manga.key))?.html()?;
		if needs_details {
			helpers::parse_details(&html, &mut manga);
		}
		if needs_chapters {
			manga.chapters = helpers::parse_chapters(&html);
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		// mtr skips the age confirmation
		let url = format!("{BASE_URL}/{}/{}?mtr=true", manga.key, chapter.key);
		let html = Request::get(url)?.string()?;
		Ok(helpers::parse_pages(&html).unwrap_or_default())
	}
}

impl ListingProvider for ZazaZa {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		qs.push("sortType", Some(&listing.id));
		helpers::search(qs, page)
	}
}

impl DeepLinkHandler for ZazaZa {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url
			.split(['?', '#'])
			.next()
			.and_then(|url| url.strip_prefix(BASE_URL))
		else {
			return Ok(None);
		};

		let mut segments = path.split('/').filter(|segment| !segment.is_empty());
		Ok(match (segments.next(), segments.next(), segments.next()) {
			(Some("list" | "collection"), ..) => None,
			// https://a.zazaza.me/naruto__A35c96
			(Some(key), None, _) => Some(DeepLinkResult::Manga { key: key.into() }),
			// https://a.zazaza.me/naruto__A35c96/vol72/700
			(Some(key), Some(volume), Some(number)) if volume.starts_with("vol") => {
				Some(DeepLinkResult::Chapter {
					manga_key: key.into(),
					key: format!("{volume}/{number}"),
				})
			}
			_ => None,
		})
	}
}

register_source!(ZazaZa, ListingProvider, DeepLinkHandler);
