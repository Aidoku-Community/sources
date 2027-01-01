use crate::models::ComicList;
use aidoku::{
	MangaPageResult, Result,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::net::{Request, Response},
	prelude::*,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub const BASE_URL: &str = "https://springtoons.org";
const API_URL: &str = "https://api.springtoons.org/api/v1";
const PAGE_SIZE: i32 = 36;

pub fn parse<T: DeserializeOwned>(response: Response) -> Result<T> {
	match response.status_code() {
		200..300 => Ok(response.get_json_owned()?),
		403 => bail!("This chapter is locked; Spring Toons only opens it to premium members"),
		404 => bail!("This is no longer on Spring Toons"),
		status => bail!("Spring Toons answered with HTTP {status}"),
	}
}

pub fn fetch<T: DeserializeOwned>(path: &str) -> Result<T> {
	parse(Request::get(format!("{API_URL}/{path}"))?.send()?)
}

// The queries behind the rows of the site's own home page
pub fn listing_params(id: &str) -> Option<QueryParameters> {
	let params: &[(&str, &str)] = match id {
		"popular" => &[("collection", "project"), ("sort", "views")],
		"trending" => &[("collection", "trending"), ("period", "week")],
		"updated" => &[
			("collection", "recently-updated"),
			("excludeProjects", "true"),
		],
		"completed" => &[("collection", "project"), ("status", "completed")],
		"added" => &[("collection", "recently-added")],
		_ => return None,
	};
	let mut qs = QueryParameters::new();
	for (name, value) in params {
		qs.push_encoded(name, Some(value));
	}
	Some(qs)
}

pub fn comics_url(mut qs: QueryParameters, page: i32) -> String {
	qs.push_encoded("limit", Some(&PAGE_SIZE.to_string()));
	qs.push_encoded("page", Some(&page.to_string()));
	format!("{API_URL}/comics?{qs}")
}

pub fn comic_page(qs: QueryParameters, page: i32) -> Result<MangaPageResult> {
	let results: ComicList = parse(Request::get(comics_url(qs, page))?.send()?)?;
	Ok(MangaPageResult {
		has_next_page: page * PAGE_SIZE < results.total,
		entries: results.items.into_iter().map(Into::into).collect(),
	})
}

// The site's page data is one flat list. Objects and arrays in it hold the positions of their
// values, and the first entry is the page itself.
pub fn page_field<T: DeserializeOwned>(table: &[Value], field: &str) -> Vec<T> {
	table
		.first()
		.and_then(|page| page.get(field))
		.and_then(|index| serde_json::from_value(resolve(table, index)).ok())
		.unwrap_or_default()
}

fn resolve(table: &[Value], index: &Value) -> Value {
	let value = index.as_u64().and_then(|index| table.get(index as usize));
	match value {
		Some(Value::Object(fields)) => Value::Object(
			fields
				.iter()
				.map(|(name, index)| (name.clone(), resolve(table, index)))
				.collect(),
		),
		Some(Value::Array(items)) => {
			Value::Array(items.iter().map(|index| resolve(table, index)).collect())
		}
		Some(value) => value.clone(),
		None => Value::Null,
	}
}

// Titles repeat the number, sometimes after the series name: `Chapter 46`, `The Name Chapter 46`,
// `Chapter 12 [END]`
pub fn chapter_title(title: &str, number: f32) -> Option<&str> {
	let title = title.trim();
	let name = title
		.split_once(&format!("Chapter {number}"))
		.map(|(_, rest)| rest)
		.filter(|rest| !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.'))
		.map_or(title, |rest| rest.trim_start_matches([' ', ':', '-']));
	(!name.is_empty()).then_some(name)
}
