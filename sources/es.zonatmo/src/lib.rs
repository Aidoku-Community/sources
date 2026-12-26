#![no_std]
use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, DynamicFilters, Filter, FilterValue,
	ImageRequestProvider, Manga, MangaPageResult, MangaStatus, MultiSelectFilter, Page,
	PageContent, PageContext, Result, Source, Viewer,
	alloc::{String, Vec, borrow::Cow, vec},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element},
		net::Request,
		std::{parse_date, send_partial_result},
	},
	prelude::*,
};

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

fn get_html(url: &str) -> Result<Document> {
	Ok(Request::get(url)?.header("Referer", REFERER).html()?)
}

/// Returns the path of a site url, without surrounding slashes, query or fragment.
fn path_from_url(url: &str) -> &str {
	let path = url
		.trim_start_matches("https://")
		.trim_start_matches("http://")
		.trim_start_matches("www.")
		.trim_start_matches("zonatmo.org");
	path.split(['?', '#'])
		.next()
		.unwrap_or_default()
		.trim_matches('/')
}

/// Manga keys look like `library/{type}/{id}/{slug}`.
fn viewer_from_key(key: &str) -> Viewer {
	match key.split('/').nth(1) {
		Some("manhwa" | "manhua" | "webtoon") => Viewer::Webtoon,
		Some("manga" | "one_shot" | "doujinshi") => Viewer::RightToLeft,
		Some("comic" | "oel") => Viewer::LeftToRight,
		_ => Viewer::Unknown,
	}
}

fn rating_from_tags(tags: &[String]) -> ContentRating {
	let has = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
	if has(&["+18", "+19", "Manhwa +19", "Adulto", "Erotica", "Smut"]) {
		ContentRating::NSFW
	} else if has(&["+15", "Ecchi", "Maduro"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

fn parse_status(html: &Document) -> MangaStatus {
	let class = html
		.select_first(".zt-hd__state")
		.and_then(|e| e.attr("class"))
		.unwrap_or_default();
	match class.rsplit("--").next().unwrap_or_default().trim() {
		"publishing" => MangaStatus::Ongoing,
		"ended" => MangaStatus::Completed,
		"hiatus" => MangaStatus::Hiatus,
		"cancelled" => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

fn select_texts(html: &Document, selector: &str) -> Vec<String> {
	html.select(selector)
		.map(|list| list.filter_map(|e| e.text()).collect())
		.unwrap_or_default()
}

fn parse_manga_card(card: &Element) -> Option<Manga> {
	let href = card.select_first("a[href*='/library/']")?.attr("href")?;
	let key: String = path_from_url(&href).into();
	Some(Manga {
		title: card.select_first("h4")?.attr("title")?,
		cover: card
			.select_first("img.cover-bg-img")
			.and_then(|img| img.attr("abs:src")),
		url: Some(format!("{BASE_URL}/{key}")),
		viewer: viewer_from_key(&key),
		key,
		..Default::default()
	})
}

/// A chapter row can contain several uploads, one for each scanlation group.
fn parse_chapter_row(row: &Element) -> Vec<Chapter> {
	let chapter_number = row
		.attr("data-chapter-number")
		.and_then(|n| n.trim().parse::<f32>().ok());
	row.select("a[href*='/view_uploads/']")
		.into_iter()
		.flatten()
		.filter_map(|link| {
			let href = link.attr("href")?;
			let key: String = path_from_url(&href).strip_prefix("view_uploads/")?.into();
			let upload = link.parent()?;
			Some(Chapter {
				chapter_number,
				date_uploaded: upload
					.select_first(".text-muted.small")
					.and_then(|e| e.text())
					.and_then(|date| parse_date(date.trim(), "dd/MM/yyyy")),
				scanlators: upload
					.select_first("a[href*='/groups/']")
					.and_then(|e| e.text())
					.map(|group| vec![group]),
				url: Some(format!("{BASE_URL}/view_uploads/{key}")),
				key,
				..Default::default()
			})
		})
		.collect()
}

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

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku_test::aidoku_test;

	const MANGA_KEY: &str = "library/manga/9521/dandadan-2";

	fn manga(key: &str) -> Manga {
		Manga {
			key: key.into(),
			..Default::default()
		}
	}

	fn select(id: &str, value: &str) -> FilterValue {
		FilterValue::Select {
			id: id.into(),
			value: value.into(),
		}
	}

	#[aidoku_test]
	fn search_finds_title() {
		let result = ZonaTmo
			.get_search_manga_list(Some("dandadan".into()), 1, Vec::new())
			.unwrap();
		let entry = result.entries.iter().find(|m| m.key == MANGA_KEY).unwrap();
		assert_eq!(entry.title, "Dandadan");
		assert!(entry.cover.is_some());
	}

	#[aidoku_test]
	fn filters_and_pagination() {
		let filters = vec![
			select("type", "manga"),
			select("status", "completed"),
			FilterValue::Sort {
				id: "sort".into(),
				index: 1,
				ascending: true,
			},
		];
		let first = ZonaTmo
			.get_search_manga_list(None, 1, filters.clone())
			.unwrap();
		let second = ZonaTmo.get_search_manga_list(None, 2, filters).unwrap();
		assert!(first.has_next_page);
		assert!(!first.entries.is_empty() && !second.entries.is_empty());
		assert!(first.entries[0].key != second.entries[0].key);
		assert!(
			first
				.entries
				.iter()
				.all(|m| m.key.starts_with("library/manga/"))
		);
	}

	#[aidoku_test]
	fn genres_include_and_exclude() {
		let search = |included: Vec<String>, excluded: Vec<String>| {
			let filter = FilterValue::MultiSelect {
				id: "genders".into(),
				included,
				excluded,
			};
			ZonaTmo
				.get_search_manga_list(None, 1, vec![filter])
				.unwrap()
				.entries
		};
		// 27 is "+18", which Jinx is tagged with
		let is_jinx = |m: &Manga| m.key.starts_with("library/manhwa/178/");
		assert!(search(vec!["27".into()], Vec::new()).iter().any(is_jinx));
		let excluded = search(Vec::new(), vec!["27".into()]);
		assert!(!excluded.is_empty() && !excluded.iter().any(is_jinx));
	}

	#[aidoku_test]
	fn details_and_chapters() {
		let manga = ZonaTmo
			.get_manga_update(manga(MANGA_KEY), true, true)
			.unwrap();
		assert_eq!(manga.title, "Dandadan");
		assert_eq!(manga.authors.unwrap(), ["Yukinobu Tatsu"]);
		assert_eq!(manga.status, MangaStatus::Ongoing);
		assert_eq!(manga.viewer, Viewer::RightToLeft);
		assert_eq!(manga.content_rating, ContentRating::Safe);
		assert!(manga.description.is_some());
		let chapters = manga.chapters.unwrap();
		assert!(chapters.len() > 200);
		assert!(chapters.iter().all(|c| c.chapter_number.is_some()));
		// date_uploaded is not checked: the test runner cannot parse dates without a time
		assert!(chapters.iter().any(|c| c.scanlators.is_some()));
	}

	#[aidoku_test]
	fn mature_webtoon_details() {
		let manga = ZonaTmo
			.get_manga_update(manga("library/manhwa/178/jinx-p1"), true, false)
			.unwrap();
		assert_eq!(manga.viewer, Viewer::Webtoon);
		assert_eq!(manga.content_rating, ContentRating::NSFW);
	}

	#[aidoku_test]
	fn pages_load() {
		let chapter = Chapter {
			key: "1133156".into(),
			..Default::default()
		};
		let pages = ZonaTmo.get_page_list(manga(MANGA_KEY), chapter).unwrap();
		assert!(pages.len() > 10);
		let PageContent::Url(url, _) = &pages[0].content else {
			panic!("expected an image url");
		};
		let request = ZonaTmo.get_image_request(url.clone(), None).unwrap();
		assert!(!request.data().unwrap().is_empty());
	}

	#[aidoku_test]
	fn dynamic_genres() {
		let filters = ZonaTmo.get_dynamic_filters().unwrap();
		assert_eq!(filters.len(), 1);
	}

	#[aidoku_test]
	fn deep_links() {
		assert!(matches!(
			ZonaTmo.handle_deep_link(format!("{BASE_URL}/{MANGA_KEY}")).unwrap(),
			Some(DeepLinkResult::Manga { key }) if key == MANGA_KEY
		));
		assert!(matches!(
			ZonaTmo.handle_deep_link(format!("{BASE_URL}/view_uploads/1133156")).unwrap(),
			Some(DeepLinkResult::Chapter { manga_key, key })
				if manga_key == MANGA_KEY && key == "1133156"
		));
		assert!(ZonaTmo.handle_deep_link(BASE_URL.into()).unwrap().is_none());
	}
}
