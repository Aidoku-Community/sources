use crate::{REFERER, TRUST_COOKIE_KEY, USER_AGENT, VERIFY_KEY, discovery, models::ChapterList};
use aidoku::{
	Chapter, FilterValue, Result,
	alloc::{String, Vec},
	helpers::uri::encode_uri_component,
	imports::{defaults::defaults_get_map, html::Document, net::Request},
	prelude::*,
};

/// Adds the headers and verification cookie BatCave expects.
pub fn prepare(request: Request) -> Request {
	let mut request = request
		.header("Referer", REFERER)
		.header("User-Agent", USER_AGENT);
	if let Some(token) =
		defaults_get_map(VERIFY_KEY).and_then(|mut cookies| cookies.remove(TRUST_COOKIE_KEY))
	{
		request = request.header("Cookie", &format!("{TRUST_COOKIE_KEY}={token}"));
	}
	request
}

/// Rejects verification and error pages that have no content.
pub fn check(html: Document) -> Result<Document> {
	let is_title_empty = html
		.select_first("title")
		.and_then(|el| el.text())
		.is_none_or(|s| s.is_empty());
	let has_content = html
		.select_first("#dle-content, .page__poster, .sect--hot, .folder-starter--main")
		.is_some();
	if is_title_empty || !has_content {
		bail!("Verification required in settings.")
	}
	Ok(html)
}

pub trait BatCaveHtml {
	fn batcave_html(self) -> Result<Document>;
}

impl BatCaveHtml for Request {
	fn batcave_html(self) -> Result<Document> {
		check(prepare(self).html()?)
	}
}

/// The chapters on a series page, newest first as the site lists them.
pub fn series_chapters(html: &Document, title: &str) -> Result<Vec<Chapter>> {
	let script_data = html
		.select_first(".page__chapters-list > script")
		.and_then(|x| x.data())
		.ok_or(error!("No script data"))?;

	let json_str = script_data
		.strip_prefix("window.__DATA__ = ")
		.and_then(|x| x.strip_suffix(";"))
		.unwrap_or_default();

	let chapter_list = serde_json::from_str::<ChapterList>(json_str)?;

	Ok(chapter_list
		.chapters
		.into_iter()
		.map(|chapter| chapter.into_chapter(chapter_list.news_id, title))
		.collect())
}

/// The `/ComicList/` path segments for the chosen filters, in the site's order.
pub fn search_segments(filters: Vec<FilterValue>) -> Result<Vec<String>> {
	let (mut years, mut publishers, mut genres, mut names) =
		(Vec::new(), Vec::new(), Vec::new(), Vec::new());
	for filter in filters {
		match filter {
			FilterValue::Range { from, to, .. } => {
				if let Some(from) = from {
					years.push(format!("y[from]={}", from));
				}
				if let Some(to) = to {
					years.push(format!("y[to]={}", to));
				}
			}
			FilterValue::MultiSelect {
				id,
				included,
				excluded,
			} => {
				let (segments, key) = match id.as_str() {
					"publisher" => (&mut publishers, "p"),
					"genre" => (&mut genres, "g"),
					_ => continue,
				};
				if !included.is_empty() {
					segments.push(format!("{key}={}", included.join(",")));
				}
				if !excluded.is_empty() {
					segments.push(format!("exc_{key}={}", excluded.join(",")));
				}
			}
			FilterValue::Text { id, value } => {
				let key = match id.as_str() {
					"author" => "w",
					"artist" => "a",
					_ => continue,
				};
				let value = value.trim();
				if !value.is_empty() {
					names.push(format!("{key}={}", encode_uri_component(value)));
				}
			}
			// A genre chip on a comic's page sends the genre's name.
			FilterValue::Select { id, value } if id == "genre" => {
				let Some((id, _)) = discovery::filter_options(&id)
					.into_iter()
					.find(|(_, name)| *name == value)
				else {
					bail!("BatCave has no list for this genre.")
				};
				genres.push(format!("g={id}"));
			}
			_ => {}
		}
	}
	Ok([years, publishers, genres, names].concat())
}

pub fn chosen_character(filters: &[FilterValue]) -> Option<&str> {
	filters.iter().find_map(|filter| match filter {
		FilterValue::Select { id, value } if id == "character" => discovery::filter_options(id)
			.into_iter()
			.any(|(known, _)| !known.is_empty() && known == *value)
			.then_some(value.as_str()),
		_ => None,
	})
}

/// The names in a series page's "Writer: A, B" line, keeping suffixes with names.
pub fn credits(line: &str, label: &str) -> Option<Vec<String>> {
	let mut names: Vec<String> = Vec::new();
	for name in line.strip_prefix(label)?.split(',').map(str::trim) {
		if matches!(name, "Jr." | "Jr" | "Sr." | "Sr" | "II" | "III" | "IV")
			&& let Some(last) = names.last_mut()
		{
			last.push_str(", ");
			last.push_str(name);
		} else if !name.is_empty() {
			names.push(name.into());
		}
	}
	Some(names).filter(|names| !names.is_empty())
}
