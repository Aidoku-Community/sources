#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageResponse, Listing, ListingProvider,
	Manga, MangaPageResult, Page, PageContext, PageImageProcessor, Result, Source,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::{canvas::ImageRef, std::send_partial_result},
	prelude::*,
};

mod helpers;
mod home;
mod markdown;
mod models;
mod reader;
mod settings;

use models::Series;
use reader::Tiles;

const BASE_URL: &str = "https://wetriedtls.com";
const API_URL: &str = "https://api.wetriedtls.com";

struct WeTriedTls;

impl Source for WeTriedTls {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut sort = 0;
		let mut author = None;
		let mut qs = QueryParameters::new();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => sort = index,
				// The site's search box also finds authors
				FilterValue::Text { value, .. } => author = Some(value),
				FilterValue::Select { id, value } if !value.is_empty() => {
					qs.push(&id, Some(&value));
				}
				FilterValue::MultiSelect {
					included, excluded, ..
				} => {
					for (name, tags) in [("tags_ids", included), ("excluded_tags_ids", excluded)] {
						if !tags.is_empty() {
							qs.push(name, Some(&format!("[{}]", tags.join(","))));
						}
					}
				}
				FilterValue::Check { id, value: 1 } => qs.push(&id, Some("true")),
				_ => {}
			}
		}
		let (order_by, order) = match sort {
			1 => ("latest", "desc"),
			2 => ("total_views", "desc"),
			3 => ("title", "asc"),
			4 => ("chapters_desc", "desc"),
			5 => ("chapters_asc", "desc"),
			_ => ("created_at", "desc"),
		};
		qs.push_encoded("orderBy", Some(order_by));
		qs.push_encoded("order", Some(order));
		if let Some(query) = query.or(author) {
			qs.push("query_string", Some(&query));
		}
		qs.push_encoded("page", Some(&page.to_string()));
		qs.push_encoded("perPage", Some("20"));
		helpers::browse_page(&format!("/query?{qs}"), page)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let series: Series = helpers::fetch(&format!("/series/{}", manga.key))?;
			manga = Manga {
				key: manga.key,
				chapters: manga.chapters,
				..series.into_details(settings::label_novels())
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
		reader::pages(&manga.key, &chapter.key)
	}
}

impl ListingProvider for WeTriedTls {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		if listing.id != "latest" {
			qs.push("series_type", Some(&listing.id));
		}
		qs.push_encoded("page", Some(&page.to_string()));
		qs.push_encoded("perPage", Some("24"));
		helpers::browse_page(&format!("/latest?{qs}"), page)
	}
}

impl PageImageProcessor for WeTriedTls {
	fn process_page_image(
		&self,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		Ok(match context.as_ref().and_then(Tiles::from_context) {
			Some(tiles) => tiles.unscramble(&response.image),
			None => response.image,
		})
	}
}

impl DeepLinkHandler for WeTriedTls {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url
			.strip_prefix(BASE_URL)
			.and_then(|path| path.strip_prefix("/series/"))
		else {
			return Ok(None);
		};
		let mut segments = path
			.split(['?', '#'])
			.next()
			.unwrap_or_default()
			.split('/')
			.filter(|segment| !segment.is_empty())
			.map(String::from);
		Ok(segments.next().map(|slug| match segments.next() {
			Some(key) => DeepLinkResult::Chapter {
				manga_key: slug,
				key,
			},
			None => DeepLinkResult::Manga { key: slug },
		}))
	}
}

register_source!(
	WeTriedTls,
	Home,
	ListingProvider,
	PageImageProcessor,
	DeepLinkHandler
);
