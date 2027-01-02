use aidoku::{
	Chapter, ContentRating, FilterValue, Manga, MangaPageResult, MangaStatus, Result, Viewer,
	alloc::{String, Vec, format},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element},
		net::{Request, Response},
		std::{current_date, parse_date_with_options},
	},
	prelude::*,
};

pub const BASE_URL: &str = "https://www.mangahere.cc";
pub const MOBILE_URL: &str = "https://m.mangahere.cc";
// The new mobile site has the lists its home rows link to.
pub const HOME_URL: &str = "https://newm.mangahere.cc";
const SORTS: [&str; 5] = ["", "?az", "?rating", "?latest", "?news"];

// Without the cookie, adult series only show a page asking for the reader's age.
pub fn request(url: &str) -> Result<Request> {
	Ok(Request::get(url)?.header("Cookie", "isAdult=1"))
}

pub fn get_html(url: &str) -> Result<Document> {
	checked_html(&request(url)?.send()?)
}

pub fn checked_html(response: &Response) -> Result<Document> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("MangaHere answered with HTTP {status}");
	}
	Ok(response.get_html()?)
}

pub fn absolute_url(path: &str) -> String {
	if path.starts_with("//") {
		format!("https:{path}")
	} else if let Some(rest) = path.strip_prefix("http://") {
		format!("https://{rest}")
	} else {
		path.into()
	}
}

pub fn manga_url(key: &str) -> String {
	format!("{BASE_URL}/manga/{key}/")
}

// "/manga/{slug}/v01/c001/2.html" is page 2 of chapter "v01/c001".
fn split_path(url: &str) -> Option<(&str, &str)> {
	let path = [BASE_URL, MOBILE_URL, HOME_URL]
		.into_iter()
		.find_map(|base| url.strip_prefix(base))
		.unwrap_or(url);
	let path = path.split(['?', '#']).next()?;
	let path = path
		.strip_prefix("/manga/")
		.or_else(|| path.strip_prefix("/roll_manga/"))?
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

pub fn card(el: &Element) -> Option<Manga> {
	let link = el.select_first("a[title]:has(img)")?;
	Some(Manga {
		key: manga_key(&attr(&link, "href")?)?,
		title: attr(&link, "title")?,
		cover: link
			.select_first("img")
			.and_then(|img| attr(&img, "src"))
			.map(|src| absolute_url(&src)),
		status: el
			.select_first(".manga-list-4-show-tag-list-2")
			.and_then(|status| status.text())
			.as_deref()
			.map_or(MangaStatus::Unknown, parse_status),
		..Default::default()
	})
}

pub fn series_card(doc: &Document, key: String) -> Option<Manga> {
	Some(Manga {
		key,
		title: doc
			.select_first(".detail-info-right-title-font")?
			.text()
			.filter(|title| !title.is_empty())?,
		cover: doc
			.select_first(".detail-info-cover-img")
			.and_then(|cover| attr(&cover, "src"))
			.map(|src| absolute_url(&src)),
		status: doc
			.select_first(".detail-info-right-title-tip")
			.and_then(|status| status.text())
			.as_deref()
			.map_or(MangaStatus::Unknown, parse_status),
		..Default::default()
	})
}

pub fn browse_page(doc: &Document) -> MangaPageResult {
	MangaPageResult {
		entries: doc
			.select("ul.manga-list-1-list > li, ul.manga-list-2 > li, ul.manga-list-4-list > li")
			.map(|items| items.filter_map(|item| card(&item)).collect())
			.unwrap_or_default(),
		has_next_page: doc
			.select_first(".pager-list-left > a:last-child")
			.and_then(|link| attr(&link, "href"))
			.is_some_and(|href| !href.starts_with("javascript")),
	}
}

pub fn link_texts(doc: &Document, selector: &str) -> Vec<String> {
	doc.select(selector)
		.map(|links| {
			links
				.filter_map(|link| link.text())
				.filter(|name| !name.is_empty())
				.collect()
		})
		.unwrap_or_default()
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
	if tags
		.iter()
		.any(|tag| matches!(tag.as_str(), "Adult" | "Smut"))
	{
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

pub fn viewer(tags: &[String]) -> Viewer {
	if tags.iter().any(|tag| tag == "Webtoons") {
		Viewer::Webtoon
	} else {
		Viewer::RightToLeft
	}
}

pub fn parse_date(label: &str) -> Option<i64> {
	let Some(age) = label.strip_suffix(" ago") else {
		return parse_date_with_options(label, "MMM dd,yyyy", "en_US_POSIX", "UTC");
	};
	let (amount, unit) = age.split_once(' ')?;
	let seconds = match unit.trim_end_matches('s') {
		"second" => 1,
		"minute" => 60,
		"hour" => 3600,
		"day" => 86400,
		_ => return None,
	};
	Some(current_date() - amount.parse::<i64>().ok()? * seconds)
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

pub fn chapter_from_row(row: &Element) -> Option<Chapter> {
	let key = chapter_key(&attr(&row.select_first("a")?, "href")?)?;
	Some(Chapter {
		// "Vol.05 Ch.001.1 - ACT V"
		title: row
			.select_first(".title3")
			.and_then(|label| label.text())
			.and_then(|label| Some(label.split_once(" - ")?.1.into())),
		date_uploaded: row
			.select_first(".title2")
			.and_then(|date| date.text())
			.and_then(|date| parse_date(&date)),
		..chapter_from_key(key)
	})
}

// Genre ids are "{search number}-{directory path}", such as "20-slice-of-life".
fn genre_numbers(genres: &[String]) -> String {
	let numbers: Vec<&str> = genres
		.iter()
		.filter_map(|genre| Some(genre.split_once('-')?.0))
		.collect();
	numbers.join(",")
}

// The directory sorts but takes one genre; the search takes every filter but ignores the sort.
pub fn search_url(query: Option<&str>, page: i32, filters: &[FilterValue]) -> String {
	let mut qs = QueryParameters::new();
	let mut use_search = query.is_some();
	let mut released = None;
	// The site's "after" choice changes nothing, so the filter leaves it out.
	let mut released_method = "eq";
	let mut sort = "";
	let mut genre = None;
	let mut status = None;

	if query.is_some() {
		qs.push("title", query);
	}
	for filter in filters {
		match filter {
			FilterValue::Select { value, .. } if value.is_empty() => {}
			FilterValue::Select { id, value } if id == "released_method" => {
				released_method = value;
			}
			FilterValue::Sort { index, .. } => {
				sort = SORTS.get(*index as usize).copied().unwrap_or_default();
			}
			FilterValue::Select { id, value } if id == "status" => {
				let number = if value == "completed" { "2" } else { "1" };
				qs.push_encoded("st", Some(number));
				status = Some(value.as_str());
			}
			FilterValue::MultiSelect {
				included, excluded, ..
			} => {
				qs.push_encoded("genres", Some(&genre_numbers(included)));
				qs.push_encoded("nogenres", Some(&genre_numbers(excluded)));
				use_search |= included.len() > 1 || !excluded.is_empty();
				genre = included
					.first()
					.and_then(|genre| Some(genre.split_once('-')?.1));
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
				use_search = true;
				qs.push(id, Some(value));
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
	if use_search {
		qs.push_encoded("page", Some(&format!("{page}")));
		return format!("{BASE_URL}/search?{qs}");
	}
	let path = match (genre, status) {
		(Some(genre), Some(status)) => format!("{genre}/{status}"),
		(Some(path), None) | (None, Some(path)) => path.into(),
		(None, None) => "directory".into(),
	};
	format!("{BASE_URL}/{path}/{page}.htm{sort}")
}
