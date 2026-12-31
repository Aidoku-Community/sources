#![no_std]
use aidoku::{
	Chapter, ContentRating, FilterValue, Manga, MangaPageResult, Result, Source, Viewer,
	alloc::{String, Vec},
	helpers::element::ElementHelpers,
	imports::{
		net::Request,
		std::{current_date, parse_date_with_options},
	},
	prelude::*,
};
use core::cmp::Reverse;
use mangathemesia::{Impl, MangaThemesia, Params, helpers::ElementImageAttr};

mod helpers;
mod models;

use models::Catalogue;

const BASE_URL: &str = "https://lagoonscans.com";
const PAGE_SIZE: usize = 40;

struct LagoonScans;

impl Impl for LagoonScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			..Default::default()
		}
	}

	// The library page searches, filters and sorts this one list in the browser.
	fn get_search_manga_list(
		&self,
		_params: &Params,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		// The list is cached for hours at each address, so the site asks for a new one every five minutes.
		let mut series = Request::get(format!(
			"{BASE_URL}/wp-content/uploads/lagoon/all.js?t={}",
			current_date() / 300
		))?
		.json_owned::<Catalogue>()?
		.into_series();

		if let Some(query) = query {
			let query = helpers::search_text(&query);
			series.retain(|entry| {
				query
					.split(|c: char| !c.is_alphanumeric())
					.all(|word| entry.names.contains(word))
			});
		}

		for filter in filters {
			match filter {
				// The list comes in update order, which the stable sorts keep between equal entries.
				FilterValue::Sort { index, .. } => match index {
					1 => series.sort_by(|a, b| b.rating.total_cmp(&a.rating)),
					2 => series.sort_by_key(|entry| Reverse(entry.chapters)),
					3 => series.sort_by_cached_key(|entry| entry.title.to_lowercase()),
					4 => series.sort_by_key(|entry| Reverse(entry.added_at)),
					_ => {}
				},
				FilterValue::Select { id, value } if !value.is_empty() => match id.as_str() {
					"status" => series.retain(|entry| entry.status.eq_ignore_ascii_case(&value)),
					"type" => series.retain(|entry| entry.kind.eq_ignore_ascii_case(&value)),
					"chapters" => {
						let minimum = value.parse().unwrap_or_default();
						series.retain(|entry| entry.chapters >= minimum);
					}
					_ => {}
				},
				FilterValue::MultiSelect { included, .. } => {
					series.retain(|entry| included.iter().all(|id| entry.genres.contains(id)));
				}
				_ => {}
			}
		}

		let start = (page.max(1) as usize - 1) * PAGE_SIZE;
		let has_next_page = series.len() > start + PAGE_SIZE;
		Ok(MangaPageResult {
			entries: series
				.into_iter()
				.skip(start)
				.take(PAGE_SIZE)
				.map(Manga::from)
				.collect(),
			has_next_page,
		})
	}

	fn get_manga_update(
		&self,
		_params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = format!("{BASE_URL}{}", manga.key);
		let html = Request::get(&url)?.html()?;
		let root = html
			.select_first("#lgs")
			.ok_or_else(|| error!("Unable to find details"))?;

		if needs_details {
			manga.title = root
				.select_first("#ti h1")
				.and_then(|el| el.text())
				.unwrap_or(manga.title);
			manga.cover = root
				.select_first("img.cvr")
				.and_then(|img| img.img_attr())
				.or(manga.cover);
			manga.description = root
				.select_first("#syn")
				.and_then(|el| el.text_with_newlines().or_else(|| el.text()))
				// Two trailing spaces keep a line break in Markdown.
				.map(|text| text.trim().replace('\n', "  \n"))
				.filter(|text| !text.is_empty());
			manga.url = Some(url);

			for row in root.select("dl > div").into_iter().flatten() {
				let Some(value) = row.select_first("dd").and_then(|el| el.text()) else {
					continue;
				};
				let names = || {
					value
						.split(',')
						.map(str::trim)
						.filter(|name| !name.is_empty())
						.map(String::from)
						.collect()
				};
				match row
					.select_first("dt")
					.and_then(|el| el.text())
					.as_deref()
					.unwrap_or_default()
				{
					"Author" => manga.authors = Some(names()),
					"Artist" => manga.artists = Some(names()),
					"Status" => manga.status = self.get_manga_status(&value),
					"Type" => {
						manga.viewer = match value.as_str() {
							"Manga" => Viewer::RightToLeft,
							"Manhwa" | "Manhua" => Viewer::Webtoon,
							"Comic" => Viewer::LeftToRight,
							_ => Viewer::Unknown,
						}
					}
					_ => {}
				}
			}

			let tags: Vec<String> = root
				.select("#ti .gn a")
				.map(|els| {
					els.filter_map(|el| el.text())
						.map(|tag| helpers::genre_name(&tag))
						.collect()
				})
				.unwrap_or_default();
			let has_tag = |names: &[&str]| {
				tags.iter()
					.any(|tag| names.iter().any(|name| tag.eq_ignore_ascii_case(name)))
			};
			manga.content_rating = if has_tag(&["adult", "erotica", "hentai", "smut"]) {
				ContentRating::NSFW
			} else if has_tag(&["ecchi", "mature"]) {
				ContentRating::Suggestive
			} else {
				ContentRating::Safe
			};
			manga.tags = Some(tags);
		}

		if needs_chapters {
			manga.chapters = root.select("#cl > li").map(|els| {
				els.filter_map(|el| {
					let url = el.select_first("a")?.attr("abs:href")?;
					let number = el.attr("data-n")?;
					let name = el.select_first(".n")?.text()?;
					// A few names add a label, such as "Pre Release".
					let title = name
						.strip_prefix(&format!("Chapter {number}"))
						.unwrap_or(&name)
						.trim();
					Some(Chapter {
						key: url.strip_prefix(BASE_URL)?.into(),
						title: (!title.is_empty()).then(|| title.into()),
						chapter_number: number.parse().ok(),
						date_uploaded: el
							.select_first("time")
							.and_then(|time| time.attr("datetime"))
							.and_then(|date| {
								parse_date_with_options(
									date,
									"yyyy-MM-dd'T'HH:mm:ssXXX",
									"en_US_POSIX",
									"UTC",
								)
							}),
						url: Some(url),
						..Default::default()
					})
				})
				.collect()
			});
		}

		Ok(manga)
	}
}

register_source!(
	MangaThemesia<LagoonScans>,
	Home,
	ImageRequestProvider,
	DeepLinkHandler
);
