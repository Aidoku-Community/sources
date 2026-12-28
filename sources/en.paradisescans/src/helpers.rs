use crate::{
	models::{ChapterItem, SeriesPage},
	settings::CONTENT_LEVELS,
};
use aidoku::{
	ContentRating, MangaPageResult, Result,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::net::{Request, Response},
	prelude::*,
};
use serde::de::DeserializeOwned;

pub const BASE_URL: &str = "https://paradisescans.com";
const PAGE_SIZE: i32 = 24;

pub fn parse<T: DeserializeOwned>(response: Response) -> Result<T> {
	match response.status_code() {
		200..300 => Ok(response.get_json_owned()?),
		404 => bail!("This is no longer on Paradise Scans"),
		status => bail!("Paradise Scans answered with HTTP {status}"),
	}
}

pub fn fetch<T: DeserializeOwned>(path: &str) -> Result<T> {
	parse(
		Request::get(format!("{BASE_URL}/api/{path}"))?
			.header("Accept", "application/json")
			.send()?,
	)
}

pub fn chapters(slug: &str) -> Result<Vec<ChapterItem>> {
	fetch(&format!("series/{slug}/chapters"))
}

// The queries behind the rows of the site's own home page
pub fn listing_params(id: &str) -> Option<QueryParameters> {
	let (sort, status, access) = match id {
		"featured" => ("sales", None, None),
		"new" => ("created_at", None, None),
		"latest" => ("latest_chapter", None, None),
		"free" => ("latest_chapter", None, Some("free")),
		"completed" => ("views", Some("completed"), None),
		_ => return None,
	};
	let mut qs = QueryParameters::new();
	qs.push_encoded("type", Some("manga"));
	qs.push_encoded("sort", Some(sort));
	if status.is_some() {
		qs.push_encoded("status", status);
	}
	if access.is_some() {
		qs.push_encoded("access", access);
	}
	Some(qs)
}

pub fn series_request(mut qs: QueryParameters, page: i32, levels: &[String]) -> Result<Request> {
	if levels.len() < CONTENT_LEVELS.len() {
		qs.push("age_ratings", Some(&levels.join(",")));
	}
	qs.push_encoded("per_page", Some(&PAGE_SIZE.to_string()));
	qs.push_encoded("page", Some(&page.to_string()));
	Ok(Request::get(format!("{BASE_URL}/api/series?{qs}"))?.header("Accept", "application/json"))
}

pub fn series_page(qs: QueryParameters, page: i32, levels: &[String]) -> Result<MangaPageResult> {
	if levels.is_empty() {
		return Ok(MangaPageResult::default());
	}
	let results: SeriesPage = parse(series_request(qs, page, levels)?.send()?)?;
	Ok(MangaPageResult {
		has_next_page: page < results.meta.last_page,
		entries: results.data.into_iter().map(Into::into).collect(),
	})
}

pub fn absolute_url(url: String) -> String {
	if url.starts_with('/') {
		format!("{BASE_URL}{url}")
	} else {
		url
	}
}

// The site stores one genre as `yaoi`, `YAOI` and `Yaoi`, and shows them all as `Yaoi`
pub fn title_case(name: &str) -> String {
	let mut start = true;
	name.trim()
		.chars()
		.map(|c| {
			let c = if start {
				c.to_ascii_uppercase()
			} else {
				c.to_ascii_lowercase()
			};
			start = matches!(c, ' ' | '-');
			c
		})
		.collect()
}

pub fn content_rating(age_rating: Option<&str>, tags: &[String]) -> ContentRating {
	let tagged = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
	match age_rating {
		Some("teen") => ContentRating::Safe,
		Some("mature") => ContentRating::Suggestive,
		Some("explicit") => ContentRating::NSFW,
		_ if tagged(&["Adult", "Smut"]) => ContentRating::NSFW,
		_ if tagged(&["Ecchi", "Mature"]) => ContentRating::Suggestive,
		_ => ContentRating::Unknown,
	}
}

// Titles repeat the number: `Chapter 5`, `Ep 5`, `(5)`, `5 - Name`
pub fn chapter_title(title: &str, number: f32) -> Option<String> {
	let title = title.trim();
	let label = title
		.find(|c: char| !c.is_ascii_alphabetic())
		.filter(|end| ["chapter", "ep", "episode"].contains(&title[..*end].to_lowercase().as_str()))
		.unwrap_or_default();
	let rest = title[label..].trim_start_matches([' ', '(']);
	let end = rest
		.find(|c: char| !c.is_ascii_digit() && c != '.')
		.unwrap_or(rest.len());
	let name = if rest[..end].parse() == Ok(number) {
		let rest = rest[end..].trim_start();
		// Without a separator the number belongs to the name
		if rest.is_empty() || rest.starts_with([')', ':', '-']) {
			rest.trim_start_matches([')', ':', '-', ' '])
		} else {
			title
		}
	} else {
		title
	};
	(!name.is_empty()).then(|| name.into())
}
