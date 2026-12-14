#![no_std]

mod api;
mod baka;
mod filters;
mod home;
mod models;
mod reader;
mod rsc;
mod settings;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider, ImageResponse,
	Listing, ListingProvider, Manga, MangaPageResult, Page, PageContext, PageImageProcessor,
	Result, Source,
	alloc::{String, Vec, format, string::ToString},
	imports::{canvas::ImageRef, net::Request, std::send_partial_result},
	prelude::*,
};
use api::{BASE_URL, BrowseParams, json_request, parse};
use filters::{detailed_tag_ids, shows_rated};
use models::{Card, CardList, ChapterList, CoverEditions, DetailedTags, Synopsis};
use rsc::Flight;

const SORTS: [&str; 7] = [
	"relevance",
	"follows",
	"rating",
	"updated",
	"added",
	"title",
	"year",
];

/// `/manga/{id}` and `/read/{chapter id}`, where a chapter id starts with its title's.
fn keys_from_url(url: &str) -> Option<(String, Option<String>)> {
	let path = url.split(['?', '#']).next()?;
	if let Some(id) = path.split("/manga/").nth(1) {
		let id = id.split('/').next()?;
		return (!id.is_empty()).then(|| (id.into(), None));
	}
	let chapter = path.split("/read/").nth(1)?.split('/').next()?;
	let (manga, _) = chapter.split_once('~')?;
	Some((manga.into(), Some(chapter.into())))
}

struct Toonkotsu;

impl Source for Toonkotsu {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if let Some((key, _)) = query.as_deref().and_then(keys_from_url)
			&& let Ok(list) =
				parse::<CardList>(json_request(format!("{BASE_URL}/api/titles?ids={key}"))?.send()?)
			&& !list.items.is_empty()
		{
			return Ok(MangaPageResult {
				entries: list.items.into_iter().map(Into::into).collect(),
				has_next_page: false,
			});
		}
		let mut params = BrowseParams::new(page);
		params.query = query;
		for filter in filters {
			match filter {
				FilterValue::Sort {
					index, ascending, ..
				} => {
					let sort = SORTS.get(index as usize).copied().unwrap_or_default();
					// Best Match needs a search term; without one the site's own order stands.
					if sort != "relevance" || params.query.is_some() {
						params.sort = Some(sort.into());
					}
					// Every sort reads best first, but titles start at A.
					params.ascending = if sort == "title" {
						!ascending
					} else {
						ascending
					};
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => match id.as_str() {
					"rating" => params.ratings = included,
					"origin" => params.origins = included,
					"status" => params.statuses = included,
					"demographic" => params.demographics = included,
					_ => {
						params.tags.extend(included);
						params.without.extend(excluded);
					}
				},
				FilterValue::Select { id, value } if !value.is_empty() => match id.as_str() {
					"mode" => params.any_tag = value == "any",
					"weight" => params.weight = Some(value),
					"score" => params.score = Some(value),
					"updated" => params.updated = Some(value),
					"added" => params.added = Some(value),
					"letter" => params.letter = Some(value),
					_ => {}
				},
				FilterValue::Text { id, value } => match id.as_str() {
					"detailedTags" => params.detailed_tags = detailed_tag_ids(&value),
					"excludedDetailedTags" => {
						params.detailed_without.extend(detailed_tag_ids(&value))
					}
					"author" | "artist" if !value.trim().is_empty() => params.author = Some(value),
					"publisher" => params.publisher = Some(value),
					_ => {}
				},
				FilterValue::Check { id, value } if id == "spoilers" => {
					params.spoilers = value == 1;
				}
				FilterValue::Range { id, from, to } => {
					let bounds = (from.map(|from| from as i32), to.map(|to| to as i32));
					match id.as_str() {
						"chapters" => params.chapters = bounds,
						"year" => params.years = bounds,
						_ => {}
					}
				}
				_ => {}
			}
		}
		params.search()
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let flight = Flight::new(rsc::request(&format!("/manga/{}", manga.key))?.send()?)?;
			// The site answers a missing title with its error page.
			let card = Card::on_page(&flight, &manga.key)
				.ok_or_else(|| error!("Toonkotsu did not return this title"))?;
			let editions = flight.find::<CoverEditions>(|object| {
				object.get("mangaId").and_then(|id| id.as_str()) == Some(manga.key.as_str())
					&& object
						.get("editions")
						.is_some_and(|editions| editions.is_object())
			});
			let ratings = settings::content_ratings();
			let show_spoilers = settings::show_spoiler_tags();
			let detailed_tags = flight
				.find::<DetailedTags>(|object| {
					object
						.get("tags")
						.and_then(|tags| tags.get(0))
						.is_some_and(|tag| tag.get("spoiler").is_some())
				})
				.map(|list| list.tags)
				.unwrap_or_default()
				.into_iter()
				.filter(|tag| (show_spoilers || !tag.spoiler) && shows_rated(tag.rated, &ratings))
				.map(|tag| tag.name)
				.collect();
			let description = flight
				.find::<Synopsis>(|object| object.len() == 1 && object.contains_key("text"))
				.map(|synopsis| synopsis.text.trim().to_string())
				.filter(|text| !text.is_empty());
			manga.copy_from(Manga {
				description,
				..card.into_full_manga(
					editions.as_ref().map(|cover| &cover.editions),
					detailed_tags,
				)
			});
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			let list: ChapterList =
				parse(json_request(format!("{BASE_URL}/api/chapters/{}", manga.key))?.send()?)?;
			manga.chapters = Some(list.into_chapters(
				&settings::blocked_groups(),
				settings::deduplicate_chapters(),
			));
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		reader::pages(&manga.key, &chapter.key)
	}
}

impl ListingProvider for Toonkotsu {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		home::listing_page(&listing.id, page)
	}
}

impl ImageRequestProvider for Toonkotsu {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(reader::page_url(url))?.header("Referer", &format!("{BASE_URL}/")))
	}
}

impl PageImageProcessor for Toonkotsu {
	fn process_page_image(
		&self,
		response: ImageResponse,
		_context: Option<PageContext>,
	) -> Result<ImageRef> {
		// A page that failed to load arrives as a placeholder with a 404.
		if response.code >= 400
			&& let Some(url) = response.request.url.as_deref()
		{
			return reader::retry(url);
		}
		// A page from the app's disk cache arrives without headers. The app decodes every image it
		// can before this, so one it could not decode is told apart by its bytes.
		let svg = response
			.headers
			.iter()
			.find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
			.map_or_else(
				|| response.image.width() <= 0.0,
				|(_, value)| value.contains("svg"),
			);
		if svg {
			let data = response.image.data();
			if reader::is_svg(&data) {
				return reader::stitch(&data);
			}
		}
		Ok(response.image)
	}
}

impl DeepLinkHandler for Toonkotsu {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(
			keys_from_url(&url).map(|(manga_key, chapter)| match chapter {
				Some(key) => DeepLinkResult::Chapter { manga_key, key },
				None => DeepLinkResult::Manga { key: manga_key },
			}),
		)
	}
}

register_source!(
	Toonkotsu,
	Home,
	ListingProvider,
	DynamicSettings,
	ImageRequestProvider,
	PageImageProcessor,
	DeepLinkHandler
);
