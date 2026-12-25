#![no_std]
mod api;
mod home;
mod models;
mod rsc;
mod settings;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, Listing,
	ListingProvider, Manga, MangaPageResult, Page, PageContext, Result, Source,
	alloc::{String, Vec, vec},
	imports::net::Request,
	prelude::*,
};
use api::{BASE_URL, SORTS, SearchParams, detail, pages, parse_path};
use models::chapter_list;

struct LGBToon;

impl Source for LGBToon {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if let Some((slug, _)) = query.as_deref().and_then(parse_path)
			&& let Ok(found) = detail(slug)
		{
			let Manga {
				key,
				title,
				cover,
				status,
				content_rating,
				..
			} = found.into();
			return Ok(MangaPageResult {
				entries: vec![Manga {
					key,
					title,
					cover,
					status,
					content_rating,
					..Default::default()
				}],
				has_next_page: false,
			});
		}

		let mut search = SearchParams::new(query);
		let mut types = Vec::new();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					if let Some(sort) = SORTS.get(index as usize) {
						search.sort = sort;
					}
				}
				FilterValue::Select { id, value } if id == "demographic" && !value.is_empty() => {
					search.subgenre = (value != "any").then_some(value);
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => match id.as_str() {
					"type" => types.extend(included),
					"genre" | "theme" => {
						search.included_tags.extend(included);
						search.excluded_tags.extend(excluded);
					}
					_ => {}
				},
				FilterValue::Text { id, value } => match id.as_str() {
					"author" | "artist" => search.author = Some(value),
					"keywords" => search.keywords = Some(value),
					_ => {}
				},
				_ => {}
			}
		}
		if !types.is_empty() {
			search.types = types;
		}
		// An included tag in search overrides its exclusion in settings.
		let included = &search.included_tags;
		search.excluded_tags.retain(|tag| !included.contains(tag));

		search.page(page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let mut detail = detail(&manga.key)?;
		let chapters = core::mem::take(&mut detail.chapters);
		if needs_details {
			manga.copy_from(detail.into());
		}
		if needs_chapters {
			manga.chapters = Some(chapter_list(
				&manga.key,
				chapters,
				settings::deduplicate_chapters(),
			));
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		pages(&manga.key, &chapter.key)
	}
}

impl ListingProvider for LGBToon {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"boys-love" | "girls-love" => SearchParams {
				subgenre: Some(listing.id),
				..SearchParams::sorted(SORTS[1])
			}
			.page(page),
			id => {
				let Some(sort) = SORTS.iter().find(|sort| **sort == id) else {
					bail!("Unknown listing");
				};
				SearchParams::sorted(sort).page(page)
			}
		}
	}
}

impl ImageRequestProvider for LGBToon {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

impl DeepLinkHandler for LGBToon {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some((slug, chapter)) = parse_path(&url) else {
			return Ok(None);
		};
		// The site links chapters by number, which several uploads can share.
		if let Some(chapter) = chapter {
			let path = format!("/chapter/{chapter}");
			let chapters = chapter_list(
				slug,
				detail(slug)?.chapters,
				settings::deduplicate_chapters(),
			);
			if let Some(found) = chapters.into_iter().find(|item| {
				item.key == chapter || item.url.as_ref().is_some_and(|url| url.ends_with(&path))
			}) {
				return Ok(Some(DeepLinkResult::Chapter {
					manga_key: slug.into(),
					key: found.key,
				}));
			}
		}
		Ok(Some(DeepLinkResult::Manga { key: slug.into() }))
	}
}

register_source!(
	LGBToon,
	Home,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler
);
