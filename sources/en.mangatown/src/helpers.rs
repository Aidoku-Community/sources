use aidoku::{
	Chapter, ContentRating, FilterValue, Manga, MangaPageResult, MangaStatus, Result, Viewer,
	alloc::{String, Vec, collections::BTreeSet, format},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element},
		net::{Request, Response},
		std::{current_date, parse_date_with_options},
	},
	prelude::*,
};

pub const BASE_URL: &str = "https://www.mangatown.com";
// The desktop home page cuts its titles short; the mobile one prints them whole.
pub const MOBILE_URL: &str = "https://m.mangatown.com";
const SORTS: [&str; 4] = ["", "?name.az", "?rating.za", "?last_chapter_time.za"];

pub fn get_html(url: &str) -> Result<Document> {
	checked_html(&Request::get(url)?.send()?)
}

pub fn checked_html(response: &Response) -> Result<Document> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("MangaTown answered with HTTP {status}");
	}
	Ok(response.get_html()?)
}

pub fn absolute_url(path: &str) -> String {
	if path.starts_with("//") {
		format!("https:{path}")
	} else if let Some(rest) = path.strip_prefix("http://") {
		format!("https://{rest}")
	} else if path.starts_with('/') {
		format!("{BASE_URL}{path}")
	} else {
		path.into()
	}
}

pub fn manga_url(key: &str) -> String {
	format!("{BASE_URL}/manga/{key}/")
}

// "/manga/{slug}/v01/c001/2.html" is page 2 of chapter "v01/c001".
fn split_path(url: &str) -> Option<(&str, &str)> {
	let path = [BASE_URL, MOBILE_URL]
		.into_iter()
		.find_map(|base| url.strip_prefix(base))
		.unwrap_or(url);
	let path = path
		.split(['?', '#'])
		.next()?
		.strip_prefix("/manga/")?
		.trim_end_matches('/');
	let (slug, rest) = path.split_once('/').unwrap_or((path, ""));
	(!slug.is_empty()).then_some((slug, rest))
}

pub fn manga_key(url: &str) -> Option<String> {
	split_path(url).map(|(slug, _)| slug.into())
}

pub fn pasted_manga_key(query: &str) -> Option<String> {
	query.starts_with("https://").then(|| manga_key(query))?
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

pub fn attr(el: &Element, name: &str) -> Option<String> {
	el.attr(name).and_then(|value| {
		let value = value.trim();
		(!value.is_empty()).then(|| value.into())
	})
}

pub fn cover(el: &Element) -> Option<String> {
	attr(&el.select_first("img")?, "src").map(|src| absolute_url(&src))
}

fn labelled(el: &Element, label: &str) -> Option<String> {
	el.select("p.view")?
		.filter_map(|line| line.text())
		.find_map(|line| line.strip_prefix(label).map(|value| value.trim().into()))
}

pub fn card(el: &Element) -> Option<Manga> {
	let link = el.select_first("a.manga_cover, a.manga-cover")?;
	Some(Manga {
		key: manga_key(&attr(&link, "href")?)?,
		title: attr(&link, "title").or_else(|| attr(&link, "rel"))?,
		cover: cover(&link),
		status: labelled(el, "Status:")
			.as_deref()
			.map_or(MangaStatus::Unknown, parse_status),
		..Default::default()
	})
}

pub fn series_card(doc: &Document, key: String) -> Option<Manga> {
	let info = doc.select_first(".detail_info")?;
	Some(Manga {
		key,
		title: doc
			.select_first("h1.title-top")?
			.text()
			.filter(|title| !title.is_empty())?,
		cover: cover(&info),
		status: detail_item(&info, "Status")
			.and_then(|status| status.text())
			.as_deref()
			.map_or(MangaStatus::Unknown, parse_status),
		..Default::default()
	})
}

pub fn cards(doc: &Document) -> Vec<Manga> {
	doc.select("ul.manga_pic_list > li, ul.post-list > li")
		.map(|items| items.filter_map(|item| card(&item)).collect())
		.unwrap_or_default()
}

pub fn browse_page(doc: &Document) -> MangaPageResult {
	MangaPageResult {
		entries: cards(doc),
		has_next_page: doc
			.select_first(".next-page a.next, .page-nav a:last-child")
			.and_then(|link| attr(&link, "href"))
			.is_some_and(|href| !href.starts_with("javascript")),
	}
}

fn detail_item(info: &Element, label: &str) -> Option<Element> {
	info.select("li")?.find(|item| {
		item.select_first("b")
			.and_then(|name| name.text())
			.is_some_and(|name| name.starts_with(label))
	})
}

pub fn detail_links(info: &Element, label: &str) -> Vec<String> {
	detail_item(info, label)
		.and_then(|item| item.select("b ~ a"))
		.map(|links| {
			links
				.filter_map(|link| link.text())
				.filter(|name| !name.is_empty())
				.collect()
		})
		.unwrap_or_default()
}

// A linked name can hold two people: "Jeokce || Songeum".
pub fn credits(info: &Element, label: &str) -> Option<Vec<String>> {
	let mut seen = BTreeSet::new();
	let names: Vec<String> = detail_links(info, label)
		.iter()
		.flat_map(|names| names.split("||"))
		.map(str::trim)
		.filter(|name| !name.is_empty() && seen.insert(String::from(*name)))
		.map(Into::into)
		.collect();
	(!names.is_empty()).then_some(names)
}

pub fn parse_status(status: &str) -> MangaStatus {
	if status.contains("Ongoing") {
		MangaStatus::Ongoing
	} else if status.contains("Completed") {
		MangaStatus::Completed
	} else {
		MangaStatus::Unknown
	}
}

pub fn content_rating(tags: &[String]) -> ContentRating {
	if tags.iter().any(|tag| tag == "Smut") {
		ContentRating::NSFW
	} else if tags
		.iter()
		.any(|tag| matches!(tag.as_str(), "Ecchi" | "Mature"))
	{
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

pub fn viewer(series_type: Option<&str>, tags: &[String]) -> Viewer {
	if matches!(series_type, Some("Manhwa" | "Manhua")) || tags.iter().any(|tag| tag == "Webtoons")
	{
		Viewer::Webtoon
	} else {
		Viewer::RightToLeft
	}
}

pub fn parse_date(label: &str) -> Option<i64> {
	if let Some(age) = label.strip_suffix(" ago") {
		let (amount, unit) = age.split_once(' ')?;
		let seconds = match unit.trim_end_matches('s') {
			"second" => 1,
			"minute" => 60,
			"hour" => 3600,
			"day" => 86400,
			_ => return None,
		};
		return Some(current_date() - amount.parse::<i64>().ok()? * seconds);
	}
	let date = label
		.trim_start_matches("Today ")
		.trim_start_matches("Yesterday ");
	parse_date_with_options(date, "MMM dd,yyyy", "en_US_POSIX", "UTC")
}

// Chapter links only carry "{series} {number}", so the numbers come from "v01/c001.5".
pub fn chapter_from_key(key: String) -> Chapter {
	let (volume, chapter) = key.rsplit_once('/').unwrap_or(("", &key));
	Chapter {
		volume_number: volume.trim_start_matches('v').parse().ok(),
		chapter_number: chapter.trim_start_matches('c').parse().ok(),
		key,
		..Default::default()
	}
}

fn chapter_title(row: &Element) -> Option<String> {
	row.select("span:not([class])")?
		.filter_map(|span| span.text())
		.find(|text| {
			!text.is_empty()
				&& !text
					.strip_prefix("Vol ")
					.is_some_and(|number| number.parse::<f32>().is_ok())
		})
}

pub fn chapter_from_row(row: &Element) -> Option<Chapter> {
	let key = chapter_key(&attr(&row.select_first("a")?, "href")?)?;
	Some(Chapter {
		title: chapter_title(row),
		date_uploaded: row
			.select_first("span.time")
			.and_then(|date| date.text())
			.and_then(|date| parse_date(&date)),
		..chapter_from_key(key)
	})
}

fn slug(name: &str) -> String {
	name.to_ascii_lowercase().replace(' ', "_")
}

// The directory sorts but takes one genre; the search takes every filter but ignores the sort.
pub fn search_url(query: Option<&str>, page: i32, filters: &[FilterValue]) -> String {
	let mut qs = QueryParameters::new();
	let mut use_search = query.is_some();
	let mut sort = "";
	let mut demographic = String::from("0");
	let mut genre = String::from("0");
	let mut status = "0";

	if query.is_some() {
		qs.push("name", query);
	}
	for filter in filters {
		match filter {
			FilterValue::Select { value, .. } if value.is_empty() => {}
			FilterValue::Sort { index, .. } => {
				sort = SORTS.get(*index as usize).copied().unwrap_or_default();
			}
			FilterValue::Select { id, value } if id == "demographic" => {
				qs.push(id, Some(value));
				demographic = slug(value);
			}
			FilterValue::Select { id, value } if id == "completed" => {
				qs.push_encoded("is_completed", Some(value));
				status = if value == "1" { "completed" } else { "ongoing" };
			}
			FilterValue::MultiSelect {
				included, excluded, ..
			} => {
				for (names, flag) in [(included, "1"), (excluded, "2")] {
					for name in names {
						qs.push(&format!("genres[{name}]"), Some(flag));
					}
				}
				use_search |= included.len() > 1 || !excluded.is_empty();
				if let Some(name) = included.first() {
					genre = slug(name);
				}
			}
			// "gt-4" is more than 4 stars.
			FilterValue::Select { id, value } if id == "rating" => {
				if let Some((method, stars)) = value.split_once('-') {
					use_search = true;
					qs.push_encoded("rating_method", Some(method));
					qs.push_encoded("rating", Some(stars));
				}
			}
			FilterValue::Text { id, value } => {
				use_search = true;
				if let Some(method) = id.strip_prefix("released-") {
					qs.push_encoded("released_method", Some(method));
					qs.push("released", Some(value));
				} else {
					qs.push(id, Some(value));
				}
			}
			_ => {}
		}
	}

	if use_search {
		qs.push_encoded("page", Some(&format!("{page}")));
		return format!("{BASE_URL}/search?{qs}");
	}
	format!("{BASE_URL}/directory/{demographic}-{genre}-0-{status}-0-0/{page}.htm{sort}")
}
