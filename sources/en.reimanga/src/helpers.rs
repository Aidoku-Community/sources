use crate::models::{ChapterItem, SeriesPage};
use aidoku::{
	ContentRating, MangaPageResult, Result,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::net::{Request, Response},
	prelude::*,
};
use serde::de::DeserializeOwned;

pub const BASE_URL: &str = "https://reimanga.net";
const PAGE_SIZE: i32 = 24;

fn checked(response: Response) -> Result<Response> {
	match response.status_code() {
		200..300 => Ok(response),
		403 => bail!("ReiManga wants a browser check; open this on its website"),
		404 => bail!("This is no longer on ReiManga"),
		status => bail!("ReiManga answered with HTTP {status}"),
	}
}

pub fn parse<T: DeserializeOwned>(response: Response) -> Result<T> {
	checked(response)?.get_json_owned()
}

pub fn api_request(path: &str) -> Result<Request> {
	Ok(Request::get(format!("{BASE_URL}/api/manga{path}"))?.header("Accept", "application/json"))
}

pub fn browse(mut qs: QueryParameters, page: i32) -> Result<MangaPageResult> {
	qs.push_encoded("page", Some(&page.to_string()));
	qs.push_encoded("limit", Some(&PAGE_SIZE.to_string()));
	let results: SeriesPage = parse(api_request(&format!("?{qs}"))?.send()?)?;
	Ok(MangaPageResult {
		has_next_page: page < results.pagination.total_pages,
		entries: results.data.into_iter().map(Into::into).collect(),
	})
}

// Chapters and reader nonces are only in the page's server component payload.
pub fn flight(path: &str) -> Result<String> {
	checked(
		Request::get(format!("{BASE_URL}{path}"))?
			.header("RSC", "1")
			.send()?,
	)?
	.get_string()
}

pub fn chapters(manga_key: &str) -> Result<Vec<ChapterItem>> {
	let page = flight(&format!("/manga/{manga_key}"))?;
	page.split_once(r#""chapters":"#)
		.and_then(|(_, json)| {
			serde_json::Deserializer::from_str(json)
				.into_iter()
				.next()?
				.ok()
		})
		.ok_or_else(|| error!("ReiManga sent no chapter list"))
}

pub fn content_rating(is_adult: bool, tags: &[String]) -> ContentRating {
	let tagged = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
	if is_adult || tagged(&["Smut"]) {
		ContentRating::NSFW
	} else if tagged(&["Ecchi", "Mature"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Unknown
	}
}

pub fn compact_count(count: u32) -> String {
	match count {
		0..1_000 => count.to_string(),
		1_000..1_000_000 => format!("{:.1}K", count as f32 / 1e3),
		_ => format!("{:.1}M", count as f32 / 1e6),
	}
}

// Names repeat the number: `Chapter 5`, `Ch.5 : (Uncensored)`, `5 - Name`
pub fn chapter_title(name: &str, number: Option<f32>) -> Option<String> {
	let name = name.trim();
	let label = name
		.find(|c: char| !c.is_ascii_alphabetic())
		.filter(|end| ["chapter", "ch", "ep", "episode"].contains(&&*name[..*end].to_lowercase()))
		.unwrap_or_default();
	let rest = name[label..].trim_start_matches(['.', ' ']);
	let end = rest
		.find(|c: char| !c.is_ascii_digit() && c != '.')
		.unwrap_or(rest.len());
	let tail = rest[end..].trim_start();
	// Without a separator the number belongs to the name
	let title = if number.is_some()
		&& rest[..end].parse().ok() == number
		&& (tail.is_empty() || tail.starts_with([':', '-', '(']))
	{
		tail.trim_start_matches([':', '-', ' '])
	} else {
		name
	};
	(!title.is_empty()).then(|| title.into())
}
