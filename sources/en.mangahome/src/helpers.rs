use aidoku::{
	Chapter, ContentRating, FilterValue, Manga, MangaPageResult, MangaStatus, Result,
	alloc::{String, Vec, format, vec},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element},
		net::{Request, Response},
		std::parse_date_with_options,
	},
	prelude::*,
};

pub const BASE_URL: &str = "https://www.mangahome.com";
const SORTS: [&str; 5] = ["views", "views_w", "rating", "last_chapter_time", "name"];

pub fn get_html(url: &str) -> Result<Document> {
	checked_html(&Request::get(url)?.send()?)
}

// The site often answers 502 when it's busy, which would otherwise read as an empty list.
pub fn checked_html(response: &Response) -> Result<Document> {
	let status = response.status_code();
	if status != 200 {
		bail!("MangaHome answered with HTTP {status}");
	}
	Ok(response.get_html()?)
}

pub fn manga_url(key: &str) -> String {
	format!("{BASE_URL}/manga/{key}")
}

// "/manga/{slug}/v01/c001/2.html" is page 2 of chapter "v01/c001".
fn split_path(url: &str) -> Option<(&str, &str)> {
	let path = url
		.strip_prefix(BASE_URL)
		.unwrap_or(url)
		.strip_prefix("/manga/")?
		.split(['?', '#'])
		.next()?
		.trim_end_matches('/');
	let (slug, rest) = path.split_once('/').unwrap_or((path, ""));
	(!slug.is_empty()).then_some((slug, rest))
}

pub fn manga_key(url: &str) -> Option<String> {
	split_path(url).map(|(slug, _)| slug.into())
}

pub fn chapter_key(url: &str) -> Option<String> {
	let (_, rest) = split_path(url)?;
	let key = match rest.rsplit_once('/') {
		Some((chapter, page)) if page.ends_with(".html") => chapter,
		_ => rest,
	};
	key.rsplit('/')
		.next()?
		.strip_prefix('c')?
		.starts_with(|digit: char| digit.is_ascii_digit())
		.then(|| key.into())
}

// Covers load without their signature, which changes daily and would have them fetched again.
pub fn cover(img: &Element) -> Option<String> {
	let src = img.attr("src")?;
	let (_, path) = src.split('?').next()?.split_once("://")?;
	Some(format!("https://{path}"))
}

// Home rows cut the visible title short and keep the whole one in `rel`.
pub fn card(item: &Element) -> Option<Manga> {
	let link = item.select_first("a:has(img)")?;
	Some(Manga {
		key: manga_key(&link.attr("href")?)?,
		title: link
			.attr("title")
			.or_else(|| link.attr("rel"))
			.filter(|title| !title.is_empty())?,
		cover: link.select_first("img").and_then(|img| cover(&img)),
		status: link
			.select_first(".sup-update")
			.and_then(|badge| badge.text())
			.as_deref()
			.map_or(MangaStatus::Unknown, parse_status),
		..Default::default()
	})
}

pub fn browse_page(doc: &Document) -> MangaPageResult {
	MangaPageResult {
		entries: doc
			.select("ul.manga-list > li")
			.map(|items| items.filter_map(|item| card(&item)).collect())
			.unwrap_or_default(),
		has_next_page: doc.select_first(".page-nav a.next").is_some(),
	}
}

pub fn link_texts(doc: &Document, selector: &str) -> Option<Vec<String>> {
	let names: Vec<String> = doc
		.select(selector)?
		.filter_map(|link| link.text())
		.filter(|name| !name.is_empty())
		.collect();
	(!names.is_empty()).then_some(names)
}

// Cards mark ongoing series as "Updated".
pub fn parse_status(status: &str) -> MangaStatus {
	if status.contains("Completed") {
		MangaStatus::Completed
	} else if status.contains("Ongoing") || status.contains("Updated") {
		MangaStatus::Ongoing
	} else {
		MangaStatus::Unknown
	}
}

pub fn content_rating(tags: &[String]) -> ContentRating {
	if tags
		.iter()
		.any(|tag| matches!(tag.as_str(), "Ecchi" | "Mature"))
	{
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

// Recent dates read "Today Jan 02,2027".
pub fn parse_date(label: &str) -> Option<i64> {
	let date = label
		.trim_start_matches("Today ")
		.trim_start_matches("Yesterday ");
	parse_date_with_options(date, "MMM dd,yyyy", "en_US_POSIX", "UTC")
}

pub fn chapter_from_key(key: String) -> Chapter {
	let (volume, chapter) = key.rsplit_once('/').unwrap_or(("", &key));
	Chapter {
		volume_number: volume.trim_start_matches('v').parse().ok(),
		chapter_number: chapter.trim_start_matches('c').parse().ok(),
		key,
		..Default::default()
	}
}

// The directory sorts but takes one filter; the search takes every filter but ignores the sort.
pub fn search_url(query: Option<&str>, page: i32, filters: &[FilterValue]) -> String {
	let mut qs = QueryParameters::new();
	let mut use_search = query.is_some();
	let mut released = None;
	// The site's "after" choice changes nothing, so the filter leaves it out.
	let mut released_method = "eq";
	let mut sort = String::new();
	let mut paths = vec![];

	if query.is_some() {
		qs.push("name", query);
	}
	for filter in filters {
		match filter {
			FilterValue::Sort {
				index, ascending, ..
			} => {
				let field = SORTS.get(*index as usize).copied().unwrap_or(SORTS[0]);
				sort = format!("?{field}.{}", if *ascending { "az" } else { "za" });
			}
			FilterValue::Select { value, .. } if value.is_empty() => {}
			FilterValue::Select { id, value } if id == "released_method" => {
				released_method = value;
			}
			FilterValue::Select { id, value } if id == "status" => {
				let completed = if value == "completed" { "1" } else { "0" };
				qs.push_encoded("is_completed", Some(completed));
				paths.push(value.clone());
			}
			// "gt-4" is more than 4 stars.
			FilterValue::Select { id, value } if id == "rating" => {
				if let Some((method, stars)) = value.split_once('-') {
					use_search = true;
					qs.push_encoded("rating_method", Some(method));
					qs.push_encoded("rating", Some(stars));
				}
			}
			FilterValue::Select { id, value } => {
				qs.push(id, Some(value));
				paths.push(value.clone());
			}
			FilterValue::MultiSelect {
				included, excluded, ..
			} => {
				qs.push_encoded("ingenres", Some(&included.join(",")));
				qs.push_encoded("exgenres", Some(&excluded.join(",")));
				use_search |= !excluded.is_empty();
				paths.extend(included.iter().map(|genre| genre.to_ascii_lowercase()));
			}
			FilterValue::Text { id, value } if id == "released" => released = Some(value.as_str()),
			FilterValue::Text { id, value } => {
				use_search = true;
				qs.push(id, Some(value));
			}
			_ => {}
		}
	}

	if let Some(year) = released {
		use_search = true;
		qs.push_encoded("released_method", Some(released_method));
		qs.push("released", Some(year));
	}
	if use_search || paths.len() > 1 {
		qs.push_encoded("page", Some(&format!("{page}")));
		return format!("{BASE_URL}/search?{qs}");
	}
	let path = paths.first().map_or("directory", String::as_str);
	format!("{BASE_URL}/{path}/{page}.html{sort}")
}
