#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, DynamicFilters, Filter, FilterValue,
	ImageRequestProvider, Manga, MangaPageResult, MultiSelectFilter, Page, PageContent,
	PageContext, Result, Source,
	alloc::{String, Vec, borrow::Cow, vec},
	helpers::uri::QueryParameters,
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};

mod helpers;
#[cfg(test)]
mod tests;

use helpers::*;

const BASE_URL: &str = "https://zonatmo.org";
const REFERER: &str = "https://zonatmo.org/";

/// Values of `order_item`, in the same order as the options in filters.json.
const SORTS: &[&str] = &[
	"likes_count",
	"alphabetically",
	"score",
	"creation",
	"release_date",
	"num_chapters",
];

struct ZonaTmo;

impl Source for ZonaTmo {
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
		if let Some(query) = query {
			params.push("title", Some(query.trim()));
		}
		for filter in &filters {
			match filter {
				FilterValue::Text { id, value } | FilterValue::Select { id, value } => {
					params.push(id, Some(value));
				}
				FilterValue::Sort {
					index, ascending, ..
				} => {
					if let Some(sort) = SORTS.get(*index as usize) {
						params.push("order_item", Some(sort));
						params.push("order_dir", Some(if *ascending { "asc" } else { "desc" }));
					}
				}
				FilterValue::MultiSelect {
					included, excluded, ..
				} => {
					for id in included {
						params.push("genders[]", Some(id));
					}
					for id in excluded {
						params.push("exclude_genders[]", Some(id));
					}
				}
				_ => {}
			}
		}

		let html = get_html(&format!("{BASE_URL}/biblioteca?page={page}&{params}"))?;
		Ok(MangaPageResult {
			entries: html
				.select("#library-grid .element")
				.map(|cards| cards.filter_map(|card| parse_manga_card(&card)).collect())
				.unwrap_or_default(),
			has_next_page: html.select_first("a[rel=next]").is_some(),
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = format!("{BASE_URL}/{}", manga.key);
		let html = get_html(&url)?;

		if needs_details {
			if let Some(title) = html.select_first("h1.zt-hd__title").and_then(|e| e.text()) {
				manga.title = title;
			}
			manga.cover = html
				.select_first(".zt-hd__cover img")
				.and_then(|img| img.attr("abs:src"))
				.or(manga.cover);
			manga.description = html.select_first("#manga-synopsis").and_then(|e| e.text());
			manga.authors = Some(select_texts(
				&html,
				".zt-hd__facts a[href*='filter_by=author']",
			));
			manga.artists = Some(select_texts(
				&html,
				".zt-hd__facts a[href*='filter_by=artist']",
			));
			let tags = select_texts(&html, "a.zt-hd__genre");
			manga.content_rating = rating_from_tags(&tags);
			manga.tags = Some(tags);
			manga.status = parse_status(&html);
			manga.viewer = viewer_from_key(&manga.key);
			manga.url = Some(url);

			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			manga.chapters = html
				.select("li.upload-link")
				.map(|rows| rows.flat_map(|row| parse_chapter_row(&row)).collect());
		}

		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let html = get_html(&format!("{BASE_URL}/view_uploads/{}", chapter.key))?;
		let pages: Vec<Page> = html
			.select("#reader-wrap img[src*='/chapters/']")
			.into_iter()
			.flatten()
			.filter_map(|img| {
				Some(Page {
					content: PageContent::url(img.attr("abs:src")?),
					..Default::default()
				})
			})
			.collect();
		if pages.is_empty() {
			bail!("No se encontraron páginas");
		}
		Ok(pages)
	}
}

impl ImageRequestProvider for ZonaTmo {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", REFERER))
	}
}

impl DynamicFilters for ZonaTmo {
	fn get_dynamic_filters(&self) -> Result<Vec<Filter>> {
		let html = get_html(&format!("{BASE_URL}/biblioteca"))?;
		let mut options: Vec<Cow<'static, str>> = Vec::new();
		let mut ids: Vec<Cow<'static, str>> = Vec::new();
		for label in html.select("label[for^='gender_']").into_iter().flatten() {
			let (Some(name), Some(target)) = (label.text(), label.attr("for")) else {
				continue;
			};
			options.push(name.into());
			ids.push(String::from(target.trim_start_matches("gender_")).into());
		}

		Ok(vec![
			MultiSelectFilter {
				id: "genders".into(),
				title: Some("Géneros".into()),
				is_genre: true,
				can_exclude: true,
				options,
				ids: Some(ids),
				..Default::default()
			}
			.into(),
		])
	}
}

impl DeepLinkHandler for ZonaTmo {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let path = path_from_url(&url);
		if path.starts_with("library/") {
			return Ok(Some(DeepLinkResult::Manga { key: path.into() }));
		}
		if let Some(key) = path.strip_prefix("view_uploads/") {
			// chapter urls don't contain the series, but the reader page links back to it
			let html = get_html(&format!("{BASE_URL}/{path}"))?;
			return Ok(html
				.select_first("link[rel=canonical][href*='/library/']")
				.and_then(|e| e.attr("href"))
				.map(|href| DeepLinkResult::Chapter {
					manga_key: path_from_url(&href).into(),
					key: key.into(),
				}));
		}
		Ok(None)
	}
}

register_source!(
	ZonaTmo,
	ImageRequestProvider,
	DynamicFilters,
	DeepLinkHandler
);
