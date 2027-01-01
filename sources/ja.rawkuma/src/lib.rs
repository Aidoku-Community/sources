#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, DynamicFilters, Filter, FilterValue, Home,
	HomeComponent, HomeComponentValue, HomeLayout, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, SelectFilter, Source,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};

mod models;
#[cfg(test)]
mod test;

use models::*;

const BASE_URL: &str = "https://rawkuma.net";
const API_URL: &str = "https://rawkuma.net/api/v1";

// the api rejects anything over 200
const CHAPTER_PAGE_SIZE: i32 = 200;

// same order as the sort options in res/filters.json
const SORT_VALUES: [&str; 5] = ["views", "rating", "updated", "created", "title"];

// keys keep the paths the site used before its redesign, so existing libraries stay valid
// ex: /manga/one-piece/ and /manga/one-piece/chapter-999.128019/
fn manga_key(slug: &str) -> String {
	format!("/manga/{slug}/")
}

fn chapter_key(slug: &str, number: f32, id: i64) -> String {
	format!("/manga/{slug}/chapter-{number}.{id}/")
}

fn manga_slug(key: &str) -> &str {
	key.trim_matches('/').trim_start_matches("manga/")
}

fn chapter_number(key: &str) -> Option<&str> {
	let (_, chapter) = key.trim_matches('/').rsplit_once("/chapter-")?;
	chapter.rsplit_once('.').map(|(number, _)| number)
}

fn manga_url(slug: &str) -> String {
	format!("{BASE_URL}/series/{slug}")
}

fn chapter_url(slug: &str, number: f32) -> String {
	format!("{BASE_URL}/series/{slug}/chapter/{number}")
}

fn chapters_request(slug: &str, page: i32) -> Result<Request> {
	Ok(Request::get(format!(
		"{API_URL}/series/{slug}/chapters?limit={CHAPTER_PAGE_SIZE}&page={page}"
	))?)
}

struct Rawkuma;

impl Source for Rawkuma {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut params = QueryParameters::new();
		params.push("page", Some(&page.to_string()));
		if query.is_some() {
			params.push("q", query.as_deref());
		}

		for filter in filters {
			match filter {
				FilterValue::Sort {
					index, ascending, ..
				} => {
					if let Some(sort) = SORT_VALUES.get(index as usize) {
						params.push("sort", Some(sort));
						params.push("order", Some(if ascending { "asc" } else { "desc" }));
					}
				}
				FilterValue::Select { id, value } if !value.is_empty() => {
					params.push(&id, Some(&value));
				}
				_ => {}
			}
		}

		Request::get(format!("{API_URL}/series?{params}"))?
			.json_owned::<ApiResponse<Vec<SeriesEntry>>>()
			.map(Into::into)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let mut requests = Vec::new();
		if needs_details {
			requests.push(Request::get(format!(
				"{API_URL}/series/{}",
				manga_slug(&manga.key)
			))?);
		}
		if needs_chapters {
			requests.push(chapters_request(manga_slug(&manga.key), 1)?);
		}
		let mut responses = Request::send_all(requests).into_iter();

		if needs_details && let Some(response) = responses.next() {
			response?
				.get_json_owned::<ApiResponse<SeriesDetails>>()?
				.data
				.update(&mut manga);
			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters && let Some(response) = responses.next() {
			let slug = manga_slug(&manga.key);
			let ApiResponse { data, pagination } =
				response?.get_json_owned::<ApiResponse<Vec<ChapterEntry>>>()?;
			let mut entries = data;
			let total_pages = pagination.map_or(1, |pagination| pagination.total_pages);
			let requests = (2..=total_pages)
				.map(|page| chapters_request(slug, page))
				.collect::<Result<Vec<_>>>()?;
			for response in Request::send_all(requests) {
				entries.extend(
					response?
						.get_json_owned::<ApiResponse<Vec<ChapterEntry>>>()?
						.data,
				);
			}
			manga.chapters = Some(
				entries
					.into_iter()
					.map(|entry| entry.into_chapter(slug))
					.collect(),
			);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let Some(number) = chapter_number(&chapter.key) else {
			bail!("malformed chapter key {}", chapter.key);
		};
		let mut images = reader_data(manga_slug(&manga.key), number)?.images;
		if images.is_empty() {
			bail!("no pages found for {}", chapter.key);
		}
		images.sort_by_key(|image| image.image_index);

		Ok(images
			.into_iter()
			.map(|image| Page {
				content: PageContent::url(image.url),
				..Default::default()
			})
			.collect())
	}
}

fn reader_data(slug: &str, number: &str) -> Result<ReaderData> {
	Ok(
		Request::get(format!("{API_URL}/series/{slug}/chapters/{number}"))?
			.json_owned::<ApiResponse<ReaderData>>()?
			.data,
	)
}

impl ListingProvider for Rawkuma {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		// the rankings are named after their sort value
		let sort = match listing.id.as_str() {
			"/latest-update/" => "updated",
			id => id,
		};
		Request::get(format!("{API_URL}/series?sort={sort}&page={page}"))?
			.json_owned::<ApiResponse<Vec<SeriesEntry>>>()
			.map(Into::into)
	}
}

impl Home for Rawkuma {
	fn get_home(&self) -> Result<HomeLayout> {
		let mut responses = Request::send_all([
			Request::get(format!("{API_URL}/home"))?,
			Request::get(format!("{API_URL}/series?sort=weekly"))?,
			Request::get(format!("{API_URL}/series?sort=monthly"))?,
		])
		.into_iter();
		let (Some(home), Some(weekly), Some(monthly)) =
			(responses.next(), responses.next(), responses.next())
		else {
			bail!("missing home responses");
		};
		let home = home?.get_json_owned::<ApiResponse<HomeData>>()?.data;
		let weekly = weekly?
			.get_json_owned::<ApiResponse<Vec<SeriesEntry>>>()?
			.data;
		let monthly = monthly?
			.get_json_owned::<ApiResponse<Vec<SeriesEntry>>>()?
			.data;

		let links = |entries: Vec<SeriesEntry>| {
			entries
				.into_iter()
				.map(|entry| Manga::from(entry).into())
				.collect()
		};
		let listing = |id: &str, name: &str| {
			Some(Listing {
				id: id.into(),
				name: name.into(),
				..Default::default()
			})
		};
		let ranking = |id: &str, name: &str, entries| HomeComponent {
			title: Some(name.into()),
			value: HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(5),
				entries: links(entries),
				listing: listing(id, name),
			},
			..Default::default()
		};
		Ok(HomeLayout {
			components: vec![
				HomeComponent {
					value: HomeComponentValue::BigScroller {
						entries: home.featured.into_iter().map(Manga::from).collect(),
						auto_scroll_interval: Some(5.0),
					},
					..Default::default()
				},
				HomeComponent {
					title: Some("Popular Today".into()),
					value: HomeComponentValue::Scroller {
						entries: links(home.popular),
						listing: listing("daily", "Daily Ranking"),
					},
					..Default::default()
				},
				HomeComponent {
					title: Some("Latest Update".into()),
					value: HomeComponentValue::MangaChapterList {
						page_size: None,
						entries: home.latest_chapters.into_iter().map(Into::into).collect(),
						listing: listing("/latest-update/", "Latest Update"),
					},
					..Default::default()
				},
				ranking("weekly", "Weekly Ranking", weekly),
				ranking("monthly", "Monthly Ranking", monthly),
			],
		})
	}
}

impl DynamicFilters for Rawkuma {
	fn get_dynamic_filters(&self) -> Result<Vec<Filter>> {
		let genres = Request::get(format!("{API_URL}/genres"))?
			.json_owned::<ApiResponse<Vec<GenreEntry>>>()?
			.data;
		let mut options = vec!["All".into()];
		let mut ids = vec!["".into()];
		for genre in genres {
			options.push(genre.name.into());
			ids.push(genre.slug.into());
		}

		Ok(vec![
			SelectFilter {
				id: "genre".into(),
				title: Some("Genre".into()),
				is_genre: true,
				options,
				ids: Some(ids),
				..Default::default()
			}
			.into(),
		])
	}
}

impl DeepLinkHandler for Rawkuma {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		let path = path.split(['?', '#']).next().unwrap_or_default();
		let segments = path.trim_matches('/').split('/').collect::<Vec<&str>>();

		Ok(match segments.as_slice() {
			// https://rawkuma.net/series/one-piece
			["series", slug] => Some(DeepLinkResult::Manga {
				key: manga_key(slug),
			}),
			// https://rawkuma.net/series/one-piece/chapter/999
			["series", slug, "chapter", number] => {
				// the url lacks the id the chapter key ends with
				let chapter = reader_data(slug, number)?.chapter;
				Some(DeepLinkResult::Chapter {
					manga_key: manga_key(slug),
					key: chapter_key(slug, chapter.number, chapter.id),
				})
			}
			_ => None,
		})
	}
}

register_source!(
	Rawkuma,
	Home,
	ListingProvider,
	DynamicFilters,
	DeepLinkHandler
);
